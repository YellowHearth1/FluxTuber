//! Shared last step of every importer: place the parts on a canvas and pack the archive.
//!
//! Importers produce parts whose root positions are in the other program's own coordinates,
//! which can be negative. This step works out where every picture ends up, makes a canvas
//! that fits them all with a small margin, and moves the root parts onto it.

use std::collections::{BTreeMap, HashMap};

use fluxtuber_format::manifest::{MAX_CANVAS_SIDE, MAX_PARTS};
use fluxtuber_format::{
    AvatarArchive, AvatarBody, Canvas, Effects, FORMAT_ID, FORMAT_VERSION, Manifest, Part, Rig,
};

use crate::error::ImportError;

/// Empty space around the drawing, in pixels, so wobbling parts are not cut off at the edge.
const CANVAS_PADDING: f64 = 16.0;

/// Longest avatar name kept from the other program.
const MAX_IMPORTED_NAME_CHARS: usize = 100;

/// A picture already put into the archive: its path there and its size in pixels.
#[derive(Debug, Clone)]
pub struct StoredPicture {
    /// Path inside the archive, `images/...`.
    pub path: String,
    /// Width and height in pixels.
    pub size: (u32, u32),
}

/// A part plus the size of its picture, which the canvas maths needs.
#[derive(Debug, Clone)]
pub struct Draft {
    /// The part; root parts still use the other program's coordinates.
    pub part: Part,
    /// Picture size in pixels, `None` for folders.
    pub size: Option<(u32, u32)>,
}

/// Places the drafts on a canvas and returns a checked archive.
pub fn finish(
    name: &str,
    mut drafts: Vec<Draft>,
    images: BTreeMap<String, Vec<u8>>,
    effects: Effects,
) -> Result<AvatarArchive, ImportError> {
    if drafts.len() > MAX_PARTS {
        return Err(ImportError::TooLarge(format!(
            "more than {MAX_PARTS} parts"
        )));
    }
    let (min, max) = bounds(&drafts).ok_or(ImportError::NothingToShow)?;
    let margin = CANVAS_PADDING + largest_sway(&drafts, &effects);
    let width = (max.0 - min.0 + 2.0 * margin).ceil();
    let height = (max.1 - min.1 + 2.0 * margin).ceil();
    let limit = f64::from(MAX_CANVAS_SIDE);
    if width > limit || height > limit {
        return Err(ImportError::TooLarge(format!(
            "the drawing is {width}x{height} pixels, the limit is {limit}"
        )));
    }
    for draft in drafts.iter_mut().filter(|d| d.part.parent.is_none()) {
        draft.part.x = round2(f64::from(draft.part.x) - min.0 + margin) as f32;
        draft.part.y = round2(f64::from(draft.part.y) - min.1 + margin) as f32;
    }
    let manifest = Manifest {
        format: FORMAT_ID.to_owned(),
        format_version: FORMAT_VERSION,
        name: clean_name(name),
        author: None,
        owner_fluxer_id: None,
        canvas: Canvas {
            width: width as u32,
            height: height as u32,
        },
        avatar: AvatarBody::Rig(Rig {
            parts: drafts.into_iter().map(|d| d.part).collect(),
        }),
        effects,
        chroma_key: None,
        costumes: Vec::new(),
        anchors: None,
        expressions: Vec::new(),
        toggles: Vec::new(),
    };
    let archive = AvatarArchive { manifest, images };
    // Writing runs every check of the format; reading it back proves the file opens anywhere.
    let bytes = archive.write()?;
    Ok(AvatarArchive::read(&bytes)?)
}

/// Rounds to hundredths so the manifest does not carry float noise like 12.000000953.
pub fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub(crate) fn clean_name(name: &str) -> String {
    let trimmed: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_IMPORTED_NAME_CHARS)
        .collect();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        "Imported avatar".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Where each part's pivot lands, its total rotation in radians and total scale.
#[derive(Debug, Clone, Copy)]
struct Placement {
    x: f64,
    y: f64,
    angle: f64,
    scale: f64,
}

/// Smallest and largest corner of all pictures, before the move onto the canvas.
fn bounds(drafts: &[Draft]) -> Option<((f64, f64), (f64, f64))> {
    let mut placed: HashMap<&str, Placement> = HashMap::new();
    let mut min = (f64::INFINITY, f64::INFINITY);
    let mut max = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    // Importers emit parents before children, so one pass is enough.
    for draft in drafts {
        let p = &draft.part;
        let base = p
            .parent
            .as_deref()
            .and_then(|id| placed.get(id).copied())
            .unwrap_or(Placement {
                x: 0.0,
                y: 0.0,
                angle: 0.0,
                scale: 1.0,
            });
        let (lx, ly) = (f64::from(p.x), f64::from(p.y));
        let (sin, cos) = base.angle.sin_cos();
        let here = Placement {
            x: base.x + base.scale * (lx * cos - ly * sin),
            y: base.y + base.scale * (lx * sin + ly * cos),
            angle: base.angle + f64::from(p.rotation_deg).to_radians(),
            scale: base.scale * f64::from(p.scale),
        };
        placed.insert(p.id.as_str(), here);
        let Some((w, h)) = draft.size else { continue };
        let (sin, cos) = here.angle.sin_cos();
        let (px, py) = (f64::from(p.pivot_x), f64::from(p.pivot_y));
        for (cx, cy) in [
            (0.0, 0.0),
            (f64::from(w), 0.0),
            (0.0, f64::from(h)),
            (f64::from(w), f64::from(h)),
        ] {
            let (dx, dy) = ((cx - px) * here.scale, (cy - py) * here.scale);
            let x = here.x + dx * cos - dy * sin;
            let y = here.y + dx * sin + dy * cos;
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        }
    }
    min.0.is_finite().then_some((min, max))
}

/// How far parts can move away from their resting place: all wobble along one chain at most,
/// plus the talking jump. Summing every wobble over-estimates a little, which is harmless.
fn largest_sway(drafts: &[Draft], effects: &Effects) -> f64 {
    let wobble: f64 = drafts
        .iter()
        .filter_map(|d| d.part.wobble)
        .map(|w| f64::from(w.x_amp.max(w.y_amp)))
        .sum();
    let jump = effects
        .bounce_on_talk
        .map_or(0.0, |b| f64::from(b.height_px));
    wobble.min(f64::from(MAX_CANVAS_SIDE) / 8.0) + jump
}
