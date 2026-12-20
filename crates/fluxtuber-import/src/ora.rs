//! OpenRaster (`.ora`) drawings, which Krita, GIMP, MyPaint and other drawing programs save:
//! every visible layer becomes a part at the place it was drawn, groups become folders, and
//! what each part does is guessed from its name (open mouth, closed eyes, hair that sways).
//!
//! The file is a zip with `mimetype` (`image/openraster`), `stack.xml` naming the layers from
//! the top down, and one PNG per layer. Written from the published OpenRaster description; no
//! code of any drawing program is used.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use fluxtuber_format::archive::{MAX_ARCHIVE_BYTES, MAX_IMAGE_BYTES, MAX_TOTAL_BYTES};
use fluxtuber_format::builder::{LayerRole, guess_sway};
use fluxtuber_format::manifest::{MAX_CANVAS_SIDE, MAX_PARTS};
use fluxtuber_format::{
    AvatarArchive, AvatarBody, Canvas, Effects, FORMAT_ID, FORMAT_VERSION, Manifest, Part, Rig,
    Visibility, Wobble,
};
use roxmltree::{Document, Node};
use zip::ZipArchive;

use crate::error::{ImportError, WarningCode, Warnings};
use crate::{Imported, png};

/// What `mimetype` holds in an OpenRaster file.
const MIMETYPE: &str = "image/openraster";

/// A soft sway for parts named like hair, ears or a tail, in pixels of a 1080 canvas.
const SWAY: Wobble = Wobble {
    x_amp: 4.0,
    x_freq: 0.6,
    y_amp: 2.0,
    y_freq: 0.9,
};

/// Whether the zip is an OpenRaster drawing.
pub fn looks_like_ora(zip: &mut ZipArchive<Cursor<&[u8]>>) -> bool {
    let Ok(mut entry) = zip.by_name("mimetype") else {
        return false;
    };
    let mut text = String::new();
    entry.by_ref().take(64).read_to_string(&mut text).is_ok() && text.trim() == MIMETYPE
}

fn bad(detail: impl Into<String>) -> ImportError {
    ImportError::BadDrawing(detail.into())
}

/// Reads one file of the zip, within the archive limits.
fn read(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    path: &str,
    limit: usize,
) -> Result<Vec<u8>, ImportError> {
    let entry = zip
        .by_name(path)
        .map_err(|_| ImportError::MissingPicture(path.to_owned()))?;
    let mut data = Vec::new();
    entry
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| bad(e.to_string()))?;
    if data.len() > limit {
        return Err(ImportError::TooLarge(format!("{path} is too big")));
    }
    Ok(data)
}

/// What the walk over `stack.xml` builds.
struct Walk<'z, 'b> {
    zip: &'z mut ZipArchive<Cursor<&'b [u8]>>,
    parts: Vec<Part>,
    images: BTreeMap<String, Vec<u8>>,
    warnings: Warnings,
    total: usize,
    /// Scale of the sway for this canvas.
    sway: f32,
}

impl Walk<'_, '_> {
    /// Visits a stack's children from the bottom up, so later parts draw on top.
    fn stack(
        &mut self,
        stack: Node,
        parent: Option<&str>,
        dx: f64,
        dy: f64,
    ) -> Result<(), ImportError> {
        let children: Vec<Node> = stack.children().filter(Node::is_element).collect();
        for node in children.into_iter().rev() {
            if node.attribute("visibility") == Some("hidden") {
                let name = node.attribute("name").unwrap_or_default();
                self.warnings.add(WarningCode::HiddenLayersSkipped, name);
                continue;
            }
            let x = dx + number(node, "x");
            let y = dy + number(node, "y");
            match node.tag_name().name() {
                "stack" => {
                    let id = format!("group-{}", self.parts.len() + 1);
                    let mut folder = self.part(&id, node, parent);
                    folder.image = None;
                    self.parts.push(folder);
                    self.stack(node, Some(&id), x, y)?;
                }
                "layer" => self.layer(node, parent, x, y)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// A part named like the layer, with the role and sway its name suggests.
    fn part(&self, id: &str, node: Node, parent: Option<&str>) -> Part {
        let name: String = node
            .attribute("name")
            .unwrap_or(id)
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        let mut part = Part {
            id: id.to_owned(),
            name: name.clone(),
            parent: parent.map(str::to_owned),
            image: None,
            x: 0.0,
            y: 0.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
            rotation_deg: 0.0,
            scale: 1.0,
            z: i32::try_from(self.parts.len()).unwrap_or(i32::MAX),
            mouth: Visibility::Any,
            eyes: Visibility::Any,
            mic: Visibility::Any,
            sound: Visibility::Any,
            wobble: None,
            flip_x: false,
            flip_y: false,
        };
        LayerRole::guess(&name).apply(&mut part);
        if guess_sway(&name) {
            part.wobble = Some(Wobble {
                x_amp: SWAY.x_amp * self.sway,
                y_amp: SWAY.y_amp * self.sway,
                ..SWAY
            });
        }
        part
    }

    fn layer(
        &mut self,
        node: Node,
        parent: Option<&str>,
        x: f64,
        y: f64,
    ) -> Result<(), ImportError> {
        let name = node.attribute("name").unwrap_or_default();
        let Some(src) = node.attribute("src") else {
            return Ok(());
        };
        let bytes = read(self.zip, src, MAX_IMAGE_BYTES)?;
        let Some((w, h)) = png::size(&bytes) else {
            self.warnings.add(WarningCode::PictureNotPng, name);
            return Ok(());
        };
        self.total += bytes.len();
        if self.total > MAX_TOTAL_BYTES {
            return Err(ImportError::TooLarge(format!(
                "unpacks to more than {MAX_TOTAL_BYTES} bytes"
            )));
        }
        if node
            .attribute("opacity")
            .and_then(|o| o.parse::<f64>().ok())
            .is_some_and(|o| o < 0.99)
        {
            self.warnings.add(WarningCode::OpacityIgnored, name);
        }
        if node
            .attribute("composite-op")
            .is_some_and(|op| op != "svg:src-over")
        {
            self.warnings.add(WarningCode::BlendModeIgnored, name);
        }
        let id = format!("layer-{}", self.parts.len() + 1);
        let path = format!("images/{id}.png");
        let mut part = self.part(&id, node, parent);
        // The pivot sits in the middle of the picture, so sways and turns look natural; the
        // part's place is that middle on the canvas (folders sit at the canvas corner).
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        part.pivot_x = cx as f32;
        part.pivot_y = cy as f32;
        part.x = (x + cx) as f32;
        part.y = (y + cy) as f32;
        part.image = Some(path.clone());
        self.images.insert(path, bytes);
        self.parts.push(part);
        Ok(())
    }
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
    let side = |a: &str| -> Result<u32, ImportError> {
        image
            .attribute(a)
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|v| (1..=MAX_CANVAS_SIDE).contains(v))
            .ok_or_else(|| {
                ImportError::TooLarge(format!("the canvas must be 1 to {MAX_CANVAS_SIDE} pixels"))
            })
    };
    let canvas = Canvas {
        width: side("w")?,
        height: side("h")?,
    };
    let stack = image
        .children()
        .find(|n| n.has_tag_name("stack"))
        .ok_or_else(|| bad("stack.xml has no layers"))?;
    let mut walk = Walk {
        zip,
        parts: Vec::new(),
        images: BTreeMap::new(),
        warnings: Warnings::default(),
        total: 0,
        sway: canvas.height as f32 / 1080.0,
    };
    walk.stack(stack, None, 0.0, 0.0)?;
    if !walk.parts.iter().any(|p| p.image.is_some()) {
        return Err(ImportError::NothingToShow);
    }
    if walk.parts.len() > MAX_PARTS {
        return Err(ImportError::TooLarge(format!(
            "more than {MAX_PARTS} layers"
        )));
    }
    let manifest = Manifest {
        format: FORMAT_ID.to_owned(),
        format_version: FORMAT_VERSION,
        name: crate::rig::clean_name(name),
        author: None,
        owner_fluxer_id: None,
        canvas,
        avatar: AvatarBody::Rig(Rig { parts: walk.parts }),
        effects: Effects::default(),
        chroma_key: None,
        costumes: Vec::new(),
        anchors: None,
    };
    let archive = AvatarArchive {
        manifest,
        images: walk.images,
    };
    // Writing runs every check of the format; reading it back proves the file opens anywhere.
    let bytes = archive.write()?;
    Ok(Imported {
        archive: AvatarArchive::read(&bytes)?,
        warnings: walk.warnings.into_vec(),
    })
}

#[cfg(test)]
mod tests;
