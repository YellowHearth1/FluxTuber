//! What OpenRaster and Krita drawings have in common: a canvas and a tree of layers and groups.
//! Each reader walks its own file and hands the layers here; this builds the avatar: every
//! visible layer a part at the place it was drawn, groups as folders, and what each part does
//! guessed from its name (open mouth, closed eyes, hair that sways). A clipping layer hangs from
//! the layer it is clipped to and shows only on it (`clip`).

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use fluxtuber_format::archive::MAX_TOTAL_BYTES;
use fluxtuber_format::builder::{LayerRole, guess_sway, guess_tail, sway};
use fluxtuber_format::manifest::{Bend, MAX_CANVAS_SIDE, MAX_PARTS, Wag};
use fluxtuber_format::{
    AvatarArchive, AvatarBody, Blend, Canvas, Effects, FORMAT_ID, FORMAT_VERSION, Manifest, Part,
    Rig, Visibility,
};
use zip::ZipArchive;

use crate::Imported;
use crate::error::{ImportError, WarningCode, Warnings};

/// How a tail drawn on its own bends: as a bend's defaults, with a soft wag and a little sag, so
/// it moves about as gently as the sway it takes the place of.
const TAIL: Bend = Bend {
    segments: 6,
    stiffness: 20.0,
    damping: 0.5,
    gravity: 0.15,
    max_deg: 45.0,
    curl_deg: 0.0,
    wag: Some(Wag {
        deg: 8.0,
        period_ms: 2_000,
    }),
    end_at: None,
};
/// Whether a group's `opacity` attribute (out of `full`) makes it see-through: FluxTuber
/// draws groups fully, so the importer warns.
pub(crate) fn see_through(opacity: Option<&str>, full: f64) -> bool {
    opacity
        .and_then(|o| o.trim().parse::<f64>().ok())
        .is_some_and(|o| o < full * 0.99)
}

/// How a layer mixes into the parts under it: how see-through it is, its blend mode, and
/// whether it is clipped to the layer under it (a clipping layer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mix {
    pub opacity: f32,
    pub blend: Blend,
    pub clipped: bool,
}

impl Mix {
    /// A layer's mix from its opacity (0 to 1, anything else is clamped) and blend mode,
    /// `None` for a mode FluxTuber cannot draw: that layer is drawn normally, with a warning.
    pub(crate) fn new(out: &mut Layered, name: &str, opacity: f64, blend: Option<Blend>) -> Self {
        if blend.is_none() {
            out.warn(WarningCode::BlendModeIgnored, name);
        }
        let opacity = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Self {
            opacity: opacity as f32,
            blend: blend.unwrap_or_default(),
            clipped: false,
        }
    }
}

/// Longest part name kept.
const MAX_NAME_CHARS: usize = 64;

pub(crate) fn bad(detail: impl Into<String>) -> ImportError {
    ImportError::BadDrawing(detail.into())
}

/// Whether the zip's `mimetype` file holds `mimetype`.
pub(crate) fn has_mimetype(zip: &mut ZipArchive<Cursor<&[u8]>>, mimetype: &str) -> bool {
    let Ok(mut entry) = zip.by_name("mimetype") else {
        return false;
    };
    let mut text = String::new();
    entry.by_ref().take(64).read_to_string(&mut text).is_ok() && text.trim() == mimetype
}

/// Reads one file of the zip, within `limit` bytes.
pub(crate) fn read(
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

/// A canvas side from the file, within the format's limits.
pub(crate) fn canvas_side(value: Option<&str>) -> Result<u32, ImportError> {
    value
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (1..=MAX_CANVAS_SIDE).contains(v))
        .ok_or_else(|| {
            ImportError::TooLarge(format!("the canvas must be 1 to {MAX_CANVAS_SIDE} pixels"))
        })
}

/// The avatar being built, part by part, from the bottom layer up.
pub(crate) struct Layered {
    canvas: Canvas,
    parts: Vec<Part>,
    images: BTreeMap<String, Vec<u8>>,
    pub(crate) warnings: Warnings,
    total: usize,
    /// The last layer that is not a clipping layer in each group (`None`: the top level): what
    /// the clipping layers above it are clipped to, with its place.
    bases: BTreeMap<Option<String>, (String, f32, f32)>,
}

impl Layered {
    pub(crate) fn new(canvas: Canvas) -> Self {
        Self {
            canvas,
            parts: Vec::new(),
            images: BTreeMap::new(),
            warnings: Warnings::default(),
            total: 0,
            bases: BTreeMap::new(),
        }
    }

    pub(crate) fn warn(&mut self, code: WarningCode, name: &str) {
        self.warnings.add(code, name);
    }

    /// A part named like the layer, with the role and sway its name suggests.
    fn part(&self, id: &str, name: &str, parent: Option<&str>) -> Part {
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME_CHARS)
            .collect();
        let name = if name.trim().is_empty() {
            id.to_owned()
        } else {
            name
        };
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
            scream: Visibility::Any,
            wobble: None,
            hop: None,
            spin: None,
            rock: None,
            breathe: None,
            drag: None,
            flip_x: false,
            flip_y: false,
            opacity: 1.0,
            blend: Blend::Normal,
            clip: false,
            ignore_bounce: false,
            tint: None,
            rainbow_ms: None,
            sheet: None,
            vowel: None,
            hit: None,
            bend: None,
            look: None,
            twist: None,
            normal_map: None,
            clip_invert: false,
            clip_to: Vec::new(),
        };
        LayerRole::guess(&name).apply(&mut part);
        part.vowel = fluxtuber_format::builder::guess_vowel(&name);
        if guess_sway(&name) {
            part.wobble = Some(sway(self.canvas.width.max(self.canvas.height)));
        }
        part
    }

    /// A folder for a group of layers; returns its id for the layers inside it. It sits at the
    /// canvas corner, so the layers in it keep their own places.
    pub(crate) fn group(&mut self, name: &str, parent: Option<&str>) -> String {
        let id = format!("group-{}", self.parts.len() + 1);
        let folder = self.part(&id, name, parent);
        self.parts.push(folder);
        id
    }

    /// A drawn layer: a PNG of `size` whose top left corner is at `x`, `y` on the canvas,
    /// mixed into the parts under it as `mix` says.
    pub(crate) fn picture(
        &mut self,
        name: &str,
        parent: Option<&str>,
        (x, y): (f64, f64),
        png: Vec<u8>,
        (w, h): (u32, u32),
        mix: Mix,
    ) -> Result<(), ImportError> {
        self.total += png.len();
        if self.total > MAX_TOTAL_BYTES {
            return Err(ImportError::TooLarge(format!(
                "unpacks to more than {MAX_TOTAL_BYTES} bytes"
            )));
        }
        let id = format!("layer-{}", self.parts.len() + 1);
        let path = format!("images/{id}.png");
        let mut part = self.part(&id, name, parent);
        // The pivot sits in the middle of the picture, so sways and turns look natural; the
        // part's place is that middle on the canvas.
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        part.pivot_x = cx as f32;
        part.pivot_y = cy as f32;
        part.x = (x + cx) as f32;
        part.y = (y + cy) as f32;
        if guess_tail(name) {
            self.bend_tail(&mut part, (x, y), (w, h));
        }
        part.image = Some(path.clone());
        part.opacity = mix.opacity;
        part.blend = mix.blend;
        let group = parent.map(str::to_owned);
        match self.bases.get(&group) {
            // A clipping layer hangs from its base, placed from the base's middle, and shows
            // only on it.
            Some((base, bx, by)) if mix.clipped => {
                part.parent = Some(base.clone());
                part.x -= bx;
                part.y -= by;
                part.clip = true;
            }
            None if mix.clipped => self.warnings.add(WarningCode::MasksIgnored, name),
            _ => {
                self.bases.insert(group, (id.clone(), part.x, part.y));
            }
        }
        self.images.insert(path, png);
        self.parts.push(part);
        Ok(())
    }

    /// A tail drawn on a layer of its own bends along its length instead of swaying, with a
    /// soft wag and a little sag in place of the sway ([`TAIL`]). It bends
    /// from its root, taken as the middle of the picture's edge nearest the middle of the
    /// canvas, where a tail usually meets the body; the pivot can be moved in the studio. A
    /// layer drawn over the whole canvas has no edge to start from and keeps its sway.
    fn bend_tail(&self, part: &mut Part, (x, y): (f64, f64), (w, h): (u32, u32)) {
        let (cw, ch) = (f64::from(self.canvas.width), f64::from(self.canvas.height));
        if (w, h) == (self.canvas.width, self.canvas.height) {
            return;
        }
        let (w, h) = (f64::from(w), f64::from(h));
        let middle = (cw / 2.0, ch / 2.0);
        let away = |(px, py): (f64, f64)| (x + px - middle.0).hypot(y + py - middle.1);
        let edges = [(0.0, h / 2.0), (w, h / 2.0), (w / 2.0, 0.0), (w / 2.0, h)];
        let Some(root) = edges
            .into_iter()
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
        else {
            return;
        };
        part.pivot_x = root.0 as f32;
        part.pivot_y = root.1 as f32;
        part.x = (x + root.0) as f32;
        part.y = (y + root.1) as f32;
        part.wobble = None;
        part.bend = Some(TAIL);
    }

    /// The finished avatar, checked like any `.fluxtuber` file.
    pub(crate) fn finish(self, name: &str) -> Result<Imported, ImportError> {
        if !self.parts.iter().any(|p| p.image.is_some()) {
            return Err(ImportError::NothingToShow);
        }
        if self.parts.len() > MAX_PARTS {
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
            canvas: self.canvas,
            avatar: AvatarBody::Rig(Rig { parts: self.parts }),
            effects: Effects::default(),
            chroma_key: None,
            costumes: Vec::new(),
            anchors: None,
            expressions: Vec::new(),
            toggles: Vec::new(),
        };
        let archive = AvatarArchive {
            manifest,
            images: self.images,
        };
        // Writing runs every check of the format; reading it back proves the file opens anywhere.
        let bytes = archive.write()?;
        Ok(Imported {
            archive: AvatarArchive::read(&bytes)?,
            warnings: self.warnings.into_vec(),
        })
    }
}
