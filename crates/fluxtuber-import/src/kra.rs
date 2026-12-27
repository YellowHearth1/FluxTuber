//! Krita's own drawing files (`.kra`), so an artist can bring a saved drawing straight in
//! without exporting it first. They become avatars as `layered` describes.
//!
//! A `.kra` file is a zip with `mimetype` (`application/x-krita`), `maindoc.xml` naming the
//! layers from the top down, and one file per paint layer under `<image name>/layers/`. A
//! layer file is a short text header and then tiles: each tile is 64 × 64 pixels, compressed
//! with LZF and stored one colour channel after another (blue, green, red, alpha for 8-bit
//! RGBA). Written from the file layout that Krita saves; no Krita code is used.

use std::io::Cursor;

use fluxtuber_format::archive::{MAX_ARCHIVE_BYTES, MAX_IMAGE_BYTES};
use fluxtuber_format::manifest::MAX_CANVAS_SIDE;
use fluxtuber_format::{Blend, Canvas};
use roxmltree::{Document, Node, ParsingOptions};
use zip::ZipArchive;

use crate::Imported;
use crate::error::{ImportError, WarningCode};
use crate::layered::{Layered, Mix, bad, canvas_side, has_mimetype, read, see_through};

mod tiles;

/// What `mimetype` holds in a Krita file.
const MIMETYPE: &str = "application/x-krita";

/// Whether the zip is a Krita drawing.
pub fn looks_like_kra(zip: &mut ZipArchive<Cursor<&[u8]>>) -> bool {
    has_mimetype(zip, MIMETYPE)
}

/// Visits a `<layers>` list from the bottom up, so later parts draw on top.
fn layers(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    out: &mut Layered,
    folder: &str,
    list: Node,
    parent: Option<&str>,
    (dx, dy): (f64, f64),
) -> Result<(), ImportError> {
    let children: Vec<Node> = list
        .children()
        .filter(|n| n.has_tag_name("layer"))
        .collect();
    for node in children.into_iter().rev() {
        let name = node.attribute("name").unwrap_or_default();
        if node.attribute("visible") == Some("0") {
            out.warn(WarningCode::HiddenLayersSkipped, name);
            continue;
        }
        if node.children().any(|n| n.has_tag_name("masks")) {
            out.warn(WarningCode::MasksIgnored, name);
        }
        let at = (dx + number(node, "x"), dy + number(node, "y"));
        match node.attribute("nodetype") {
            Some("grouplayer") => {
                if see_through(node.attribute("opacity"), 255.0) {
                    out.warn(WarningCode::OpacityIgnored, name);
                }
                let id = out.group(name, parent);
                if let Some(inner) = node.children().find(|n| n.has_tag_name("layers")) {
                    layers(zip, out, folder, inner, Some(&id), at)?;
                }
            }
            Some("paintlayer") => paint_layer(zip, out, folder, node, parent, at)?,
            _ => out.warn(WarningCode::UnsupportedLayersSkipped, name),
        }
    }
    Ok(())
}

fn paint_layer(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    out: &mut Layered,
    folder: &str,
    node: Node,
    parent: Option<&str>,
    (x, y): (f64, f64),
) -> Result<(), ImportError> {
    let name = node.attribute("name").unwrap_or_default();
    // Only 8-bit RGBA is read; deeper colour or other colour models are left out.
    if node.attribute("colorspacename") != Some("RGBA") {
        out.warn(WarningCode::UnsupportedLayersSkipped, name);
        return Ok(());
    }
    let Some(file) = node.attribute("filename") else {
        return Ok(());
    };
    if file.contains(['/', '\\']) || file.starts_with('.') {
        return Err(bad("a layer file name is not a plain name"));
    }
    let opacity = node
        .attribute("opacity")
        .and_then(|o| o.trim().parse::<f64>().ok())
        .map_or(1.0, |o| o / 255.0);
    let blend = match node.attribute("compositeop").unwrap_or("normal") {
        "normal" => Some(Blend::Normal),
        "multiply" => Some(Blend::Multiply),
        "screen" => Some(Blend::Screen),
        "add" | "linear_dodge" => Some(Blend::Add),
        "overlay" => Some(Blend::Overlay),
        _ => None,
    };
    let mut mix = Mix::new(out, name, opacity, blend);
    mix.clipped = inherits_alpha(node);
    let data = read(zip, &format!("{folder}/layers/{file}"), MAX_IMAGE_BYTES)?;
    let Some(drawn) = tiles::decode(&data, 2 * MAX_CANVAS_SIDE)? else {
        // An empty layer: nothing drawn on it.
        return Ok(());
    };
    let at = (x + f64::from(drawn.left), y + f64::from(drawn.top));
    let size = (drawn.width, drawn.height);
    out.picture(name, parent, at, drawn.png()?, size, mix)
}

/// Krita's «Inherit Alpha»: the layer's alpha channel is switched off in `channelflags` (a 1 or
/// a 0 for each channel, alpha last in RGBA), so it shows only where the layers under it are.
/// FluxTuber clips it as a clipping layer: to the nearest picture under it.
fn inherits_alpha(node: Node) -> bool {
    node.attribute("channelflags").is_some_and(|flags| {
        flags.len() == 4 && flags.ends_with('0') && flags.bytes().all(|b| b == b'0' || b == b'1')
    })
}

fn number(node: Node, attribute: &str) -> f64 {
    node.attribute(attribute)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// Converts a Krita drawing into an avatar on the drawing's own canvas.
pub fn import(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Imported, ImportError> {
    let xml = read(zip, "maindoc.xml", MAX_ARCHIVE_BYTES)?;
    let text = String::from_utf8(xml).map_err(|_| bad("maindoc.xml is not UTF-8"))?;
    // Krita names its document type at the top; roxmltree reads such a line only when asked
    // and still expands no outside entities.
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(&text, options).map_err(|e| bad(e.to_string()))?;
    let image = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("IMAGE"))
        .ok_or_else(|| bad("maindoc.xml has no image"))?;
    let canvas = Canvas {
        width: canvas_side(image.attribute("width"))?,
        height: canvas_side(image.attribute("height"))?,
    };
    let folder = image.attribute("name").unwrap_or_default();
    if folder.is_empty() || folder.contains(['/', '\\']) || folder.starts_with('.') {
        return Err(bad("the image name is not a plain name"));
    }
    let top = image
        .children()
        .find(|n| n.has_tag_name("layers"))
        .ok_or_else(|| bad("maindoc.xml has no layers"))?;
    let mut out = Layered::new(canvas);
    layers(zip, &mut out, folder, top, None, (0.0, 0.0))?;
    out.finish(name)
}

#[cfg(test)]
mod tests;
