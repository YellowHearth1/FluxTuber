//! OpenRaster (`.ora`) drawings, which Krita, GIMP, MyPaint and other drawing programs save,
//! become avatars as `layered` describes.
//!
//! The file is a zip with `mimetype` (`image/openraster`), `stack.xml` naming the layers from
//! the top down, and one PNG per layer. Written from the published OpenRaster description; no
//! code of any drawing program is used.

use std::io::Cursor;

use fluxtuber_format::archive::{MAX_ARCHIVE_BYTES, MAX_IMAGE_BYTES};
use fluxtuber_format::manifest::MAX_CANVAS_SIDE;
use fluxtuber_format::{Blend, Canvas};
use roxmltree::{Document, Node};
use zip::ZipArchive;

use crate::drawn::{MAX_LAYER_PIXELS, trim};
use crate::error::{ImportError, WarningCode};
use crate::layered::{Layered, Mix, bad, canvas_side, has_mimetype, read, see_through};
use crate::{Imported, png};

/// What `mimetype` holds in an OpenRaster file.
const MIMETYPE: &str = "image/openraster";

/// Whether the zip is an OpenRaster drawing.
pub fn looks_like_ora(zip: &mut ZipArchive<Cursor<&[u8]>>) -> bool {
    has_mimetype(zip, MIMETYPE)
}

/// Visits a stack's children from the bottom up, so later parts draw on top.
fn stack(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    out: &mut Layered,
    node: Node,
    parent: Option<&str>,
    (dx, dy): (f64, f64),
) -> Result<(), ImportError> {
    let children: Vec<Node> = node.children().filter(Node::is_element).collect();
    for child in children.into_iter().rev() {
        let name = child.attribute("name").unwrap_or_default();
        if child.attribute("visibility") == Some("hidden") {
            out.warn(WarningCode::HiddenLayersSkipped, name);
            continue;
        }
        let at = (dx + number(child, "x"), dy + number(child, "y"));
        match child.tag_name().name() {
            "stack" => {
                if see_through(child.attribute("opacity"), 1.0) {
                    out.warn(WarningCode::OpacityIgnored, name);
                }
                let id = out.group(name, parent);
                stack(zip, out, child, Some(&id), at)?;
            }
            "layer" => layer(zip, out, child, parent, at)?,
            _ => {}
        }
    }
    Ok(())
}

fn layer(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    out: &mut Layered,
    node: Node,
    parent: Option<&str>,
    at: (f64, f64),
) -> Result<(), ImportError> {
    let name = node.attribute("name").unwrap_or_default();
    let Some(src) = node.attribute("src") else {
        return Ok(());
    };
    let bytes = read(zip, src, MAX_IMAGE_BYTES)?;
    let Some((w, h)) = png::size(&bytes) else {
        out.warn(WarningCode::PictureNotPng, name);
        return Ok(());
    };
    if w > 2 * MAX_CANVAS_SIDE
        || h > 2 * MAX_CANVAS_SIDE
        || u64::from(w) * u64::from(h) > MAX_LAYER_PIXELS
    {
        return Err(ImportError::TooLarge(
            "a layer is bigger than the canvas allows".into(),
        ));
    }
    let opacity = node
        .attribute("opacity")
        .and_then(|o| o.trim().parse::<f64>().ok())
        .unwrap_or(1.0);
    let blend = match node.attribute("composite-op").unwrap_or("svg:src-over") {
        "svg:src-over" => Some(Blend::Normal),
        "svg:multiply" => Some(Blend::Multiply),
        "svg:screen" => Some(Blend::Screen),
        "svg:plus" => Some(Blend::Add),
        "svg:overlay" => Some(Blend::Overlay),
        _ => None,
    };
    let mix = Mix::new(out, name, opacity, blend);
    // Many programs save every layer as big as the canvas: keep only what is drawn, so the
    // part's pivot sits on the drawing and an empty layer adds no part.
    let Ok(picture) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) else {
        out.warn(WarningCode::PictureNotPng, name);
        return Ok(());
    };
    let rgba = picture.into_rgba8().into_raw();
    let Some(drawn) = trim(rgba, w as usize, h as usize, 0, 0) else {
        return Ok(());
    };
    let at = (at.0 + f64::from(drawn.left), at.1 + f64::from(drawn.top));
    let size = (drawn.width, drawn.height);
    let png = if size == (w, h) { bytes } else { drawn.png()? };
    out.picture(name, parent, at, png, size, mix)
}

fn number(node: Node, attribute: &str) -> f64 {
    node.attribute(attribute)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// Converts an OpenRaster drawing into an avatar on the drawing's own canvas.
pub fn import(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Imported, ImportError> {
    let xml = read(zip, "stack.xml", MAX_ARCHIVE_BYTES)?;
    let text = String::from_utf8(xml).map_err(|_| bad("stack.xml is not UTF-8"))?;
    let doc = Document::parse(&text).map_err(|e| bad(e.to_string()))?;
    let image = doc.root_element();
    if image.tag_name().name() != "image" {
        return Err(bad("stack.xml has no image"));
    }
    let canvas = Canvas {
        width: canvas_side(image.attribute("w"))?,
        height: canvas_side(image.attribute("h"))?,
    };
    let top = image
        .children()
        .find(|n| n.has_tag_name("stack"))
        .ok_or_else(|| bad("stack.xml has no layers"))?;
    let mut out = Layered::new(canvas);
    stack(zip, &mut out, top, None, (0.0, 0.0))?;
    out.finish(name)
}

mod template;

pub use template::{TEMPLATE_SIDE, template, template_layers};

#[cfg(test)]
mod tests;
