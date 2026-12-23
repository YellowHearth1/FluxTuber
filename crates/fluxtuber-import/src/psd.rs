//! Layered PSD drawings (`.psd`), the format Photoshop, Krita, GIMP, Photopea and many other
//! programs can save. They become avatars as `layered` describes.
//!
//! A PSD file is a header, three length-prefixed sections, and the merged picture. The fourth
//! part, layer and mask information, lists the layers from the bottom up: each record gives
//! the layer's rectangle, its channels, blend mode, opacity, visibility and name; folders are
//! marked by a section divider record below their layers and a folder record above them. The
//! channel pixels follow the records, layer by layer, raw or PackBits-compressed. Written from
//! Adobe's published file format description; no other program's code is used.

use fluxtuber_format::manifest::MAX_CANVAS_SIDE;
use fluxtuber_format::{Blend, Canvas};

use crate::Imported;
use crate::drawn::trim;
use crate::error::{ImportError, WarningCode};
use crate::layered::{Layered, Mix, bad};

mod read;
mod records;

use read::Reader;
use records::{Record, Section};

/// The first bytes of every PSD file.
const MAGIC: &[u8; 4] = b"8BPS";
/// File version 1; version 2 is the large-document format (PSB), not read here.
const VERSION: u16 = 1;
/// Colour mode RGB.
const RGB: u16 = 3;

/// Whether the bytes are a PSD drawing.
pub fn looks_like_psd(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// The header's canvas, after checking the file is one FluxTuber reads.
fn header(r: &mut Reader) -> Result<Canvas, ImportError> {
    if r.take(4)? != MAGIC {
        return Err(ImportError::NotRecognised);
    }
    if r.u16()? != VERSION {
        return Err(bad(
            "this is a large-document file (PSB); save the drawing as a plain PSD",
        ));
    }
    r.take(6)?;
    let _channels = r.u16()?;
    let height = r.u32()?;
    let width = r.u32()?;
    let depth = r.u16()?;
    let mode = r.u16()?;
    if depth != 8 || mode != RGB {
        return Err(bad(
            "FluxTuber reads 8-bit RGB PSD files; change the image mode to 8-bit RGB and save again",
        ));
    }
    let side = |v: u32| {
        if (1..=MAX_CANVAS_SIDE).contains(&v) {
            Ok(v)
        } else {
            Err(ImportError::TooLarge(format!(
                "the canvas must be 1 to {MAX_CANVAS_SIDE} pixels"
            )))
        }
    };
    Ok(Canvas {
        width: side(width)?,
        height: side(height)?,
    })
}

/// A layer or a folder of layers, in drawing order from the bottom up.
enum Node {
    Layer(usize),
    Folder(usize, Vec<Node>),
}

/// Puts the flat record list into folders. A divider opens a folder below its layers, and the
/// folder's own record closes it above them; a folder left open is flattened into its parent.
fn tree(records: &[Record<'_>]) -> Vec<Node> {
    let mut open: Vec<Vec<Node>> = vec![Vec::new()];
    for (i, record) in records.iter().enumerate() {
        match record.section {
            Section::Divider => open.push(Vec::new()),
            Section::Folder if open.len() > 1 => {
                let inside = open.pop().unwrap_or_default();
                if let Some(parent) = open.last_mut() {
                    parent.push(Node::Folder(i, inside));
                }
            }
            Section::Folder => {}
            Section::Layer => {
                if let Some(level) = open.last_mut() {
                    level.push(Node::Layer(i));
                }
            }
        }
    }
    while open.len() > 1 {
        let inside = open.pop().unwrap_or_default();
        if let Some(parent) = open.last_mut() {
            parent.extend(inside);
        }
    }
    open.pop().unwrap_or_default()
}

/// Adds the nodes to the avatar, bottom first so later parts draw on top.
fn emit(
    out: &mut Layered,
    records: &[Record<'_>],
    nodes: &[Node],
    parent: Option<&str>,
) -> Result<(), ImportError> {
    for node in nodes {
        match node {
            Node::Folder(i, inside) => {
                let Some(folder) = records.get(*i) else {
                    continue;
                };
                if folder.hidden {
                    out.warn(WarningCode::HiddenLayersSkipped, &folder.name);
                    continue;
                }
                let id = out.group(&folder.name, parent);
                emit(out, records, inside, Some(&id))?;
            }
            Node::Layer(i) => {
                if let Some(layer) = records.get(*i) {
                    picture(out, layer, parent)?;
                }
            }
        }
    }
    Ok(())
}

/// One pixel layer: its channels put together into RGBA and trimmed to what is drawn.
fn picture(out: &mut Layered, layer: &Record<'_>, parent: Option<&str>) -> Result<(), ImportError> {
    let name = layer.name.as_str();
    if layer.hidden {
        out.warn(WarningCode::HiddenLayersSkipped, name);
        return Ok(());
    }
    let (w, h) = layer.size();
    if w == 0 || h == 0 {
        return Ok(());
    }
    let opacity = f64::from(layer.opacity) / 255.0 * f64::from(layer.fill) / 255.0;
    let blend = match &layer.blend {
        b"norm" | b"pass" => Some(Blend::Normal),
        b"mul " => Some(Blend::Multiply),
        b"scrn" => Some(Blend::Screen),
        b"lddg" => Some(Blend::Add),
        b"over" => Some(Blend::Overlay),
        _ => None,
    };
    let mut mix = Mix::new(out, name, opacity, blend);
    mix.clipped = layer.clipping;
    if layer.masked() {
        out.warn(WarningCode::MasksIgnored, name);
    }
    let Some(rgba) = layer.rgba()? else {
        out.warn(WarningCode::UnsupportedLayersSkipped, name);
        return Ok(());
    };
    let Some(drawn) = trim(rgba, w, h, i64::from(layer.left), i64::from(layer.top)) else {
        return Ok(());
    };
    let at = (f64::from(drawn.left), f64::from(drawn.top));
    let size = (drawn.width, drawn.height);
    out.picture(name, parent, at, drawn.png()?, size, mix)
}

/// Converts a PSD drawing into an avatar on the drawing's own canvas.
pub fn import(bytes: &[u8], name: &str) -> Result<Imported, ImportError> {
    let mut r = Reader::new(bytes);
    let canvas = header(&mut r)?;
    // Colour mode data and image resources are not needed: skip both.
    for _ in 0..2 {
        let len = r.u32()?;
        r.take(len as usize)?;
    }
    let len = r.u32()?;
    let mut layers_and_masks = r.sub(len as usize)?;
    let info_len = layers_and_masks.u32()?;
    let mut info = layers_and_masks.sub(info_len as usize)?;
    let records = if info_len == 0 {
        Vec::new()
    } else {
        records::read(&mut info, 2 * MAX_CANVAS_SIDE)?
    };
    if records.iter().all(|r| r.section != Section::Layer) {
        // Only the merged picture: the drawing has no layers to make parts of.
        return Err(bad(
            "the PSD file has no layers; save it with its layers kept",
        ));
    }
    let mut out = Layered::new(canvas);
    emit(&mut out, &records, &tree(&records), None)?;
    out.finish(name)
}

#[cfg(test)]
mod tests;
