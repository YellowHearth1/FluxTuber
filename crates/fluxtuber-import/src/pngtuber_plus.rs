//! PNGTuber Plus saves (`.save`) to FluxTuber.
//!
//! Written from the observable structure of the files; no code of PNGTuber Plus is used. A save
//! is one JSON object whose values are sprites:
//!
//! - `identification` (a number) and `parentId` (the parent's number, or `null` at the top);
//! - `imageData`: the picture as a base64 PNG; `path` only names it;
//! - `pos` and `offset` as Godot text, `Vector2(x, y)`;
//! - `zindex`: draw order, added up down the tree;
//! - `showTalk` and `showBlink`: 0 always, 1 only while silent (eyes open), 2 only while talking
//!   (blinking);
//! - `costumeLayers`: the text `[1, 1, 0, ...]`, whether the sprite shows in each of the ten
//!   costumes; costume 1 is the avatar as it starts;
//! - `xAmp`, `xFrq`, `yAmp`, `yFrq`: a sway of `sin(frame · frq) · amp` pixels at 60 frames a
//!   second;
//! - `ignoreBounce`: the sprite stays put while the avatar jumps;
//! - `frames` and `animSpeed`: a sprite sheet of `frames` pictures side by side, played as
//!   [`sheet`] says;
//! - `drag`, `stretchAmount` and `rotDrag`: the sprite trails behind, stretches and turns,
//!   brought over as a FluxTuber `drag` (see [`crate::drag`]);
//! - `toggle`: a key that shows and hides the sprite with everything under it, brought over as
//!   a FluxTuber toggle (see [`toggles`]);
//! - `rLimitMin` and `rLimitMax`: how far the sprite may turn either way, kept as the drag's
//!   `turn_min` and `turn_max` within FluxTuber's own 90 degrees;
//! - `clipped`: drawn only inside the parent, reported for a sprite with no parent.
//!
//! Placement: a sprite's origin sits at `pos` from its parent's origin, and its picture is drawn
//! centred at `offset` from its own origin. FluxTuber puts the pivot on that origin, so the
//! pivot inside the picture is `(width / 2 - offset.x, height / 2 - offset.y)`. Only top-level
//! sprites were seen in real saves; nested ones follow the same rule.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

use fluxtuber_format::archive::MAX_IMAGE_BYTES;
use fluxtuber_format::manifest::{MAX_SHEET_FPS, MAX_SHEET_SIDE};
use fluxtuber_format::{Effects, Part, Sheet, Visibility, Wobble};
use serde_json::{Map, Value};

use crate::Imported;
use crate::error::{ImportError, WarningCode, Warnings};
use crate::png;
use crate::remix::visibility_expressions;
use crate::rig::{Draft, StoredPicture, finish, round2};

mod settings;
mod toggles;

pub use settings::apply as apply_settings;

/// Frames per second the sway counts in.
const FRAMES_PER_SECOND: f64 = 60.0;

/// Costumes a save has room for.
const COSTUMES: usize = 10;

/// Deepest nesting followed; deeper sprites mean a damaged file.
const MAX_DEPTH: usize = 64;

/// How far into the file the sprite keys must show up for it to count as a save.
const SNIFF_BYTES: usize = 64 * 1024;

/// True when the bytes look like a PNGTuber Plus save: a JSON object with sprite keys near the
/// start. [`import`] still checks everything.
pub fn looks_like_pngtuber_plus(bytes: &[u8]) -> bool {
    let start = bytes.iter().position(|b| !b.is_ascii_whitespace());
    if start.is_none_or(|i| bytes[i] != b'{') {
        return false;
    }
    let head = &bytes[..bytes.len().min(SNIFF_BYTES)];
    let has = |key: &[u8]| head.windows(key.len()).any(|w| w == key);
    has(b"\"identification\"") && has(b"\"costumeLayers\"")
}

/// One sprite with the values the importer uses.
struct Sprite<'a> {
    id: i64,
    parent: Option<i64>,
    name: String,
    fields: &'a Map<String, Value>,
}

impl Sprite<'_> {
    fn num(&self, key: &str) -> f64 {
        self.fields.get(key).and_then(Value::as_f64).unwrap_or(0.0)
    }

    fn vec2(&self, key: &str) -> Result<(f64, f64), ImportError> {
        match self.fields.get(key) {
            None | Some(Value::Null) => Ok((0.0, 0.0)),
            Some(Value::String(text)) => vector2(text).ok_or_else(|| bad(&self.name, key)),
            Some(_) => Err(bad(&self.name, key)),
        }
    }

    fn flag(&self, key: &str) -> bool {
        self.fields
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

fn bad(name: &str, key: &str) -> ImportError {
    ImportError::BadPngtuberPlus(format!("{name}: {key} is not readable"))
}

/// Converts a PNGTuber Plus save. `name` becomes the avatar name, usually the file name.
pub fn import(bytes: &[u8], name: &str) -> Result<Imported, ImportError> {
    let root: Map<String, Value> = serde_json::from_slice(bytes)
        .map_err(|_| ImportError::BadPngtuberPlus("the file is not a JSON object".into()))?;
    let sprites = read_sprites(&root)?;
    let mut warnings = Warnings::default();
    let mut builder = Builder {
        sprites: &sprites,
        warnings: &mut warnings,
        drafts: Vec::new(),
        images: BTreeMap::new(),
        stored: HashMap::new(),
        done: HashSet::new(),
        shown_in: Vec::new(),
        toggle_roots: Vec::new(),
    };
    refuse_loops(&sprites)?;
    let known: HashSet<i64> = sprites.iter().map(|s| s.id).collect();
    for (index, sprite) in sprites.iter().enumerate() {
        match sprite.parent {
            None => builder.add(index, None, 0)?,
            Some(parent) if !known.contains(&parent) => {
                builder.warnings.add(WarningCode::OrphanMoved, &sprite.name);
                builder.add(index, None, 0)?;
            }
            Some(_) => {}
        }
    }
    let blinks = builder
        .drafts
        .iter()
        .any(|d| d.part.eyes == Visibility::Closed);
    let expressions = visibility_expressions(&builder.shown_in, |k| format!("costume-{}", k + 1));
    let (toggles, cut) = toggles::toggles(&builder.toggle_roots, &builder.drafts);
    for toggle in &toggles {
        let key = toggle.label.as_deref().unwrap_or(&toggle.name);
        builder.warnings.add(WarningCode::ToggleKeysNotKept, key);
    }
    if cut {
        builder.warnings.add(WarningCode::ToggleKeysNotKept, "…");
    }
    let (drafts, images) = (builder.drafts, builder.images);
    let defaults = Effects::default();
    let effects = Effects {
        bounce_on_talk: defaults.bounce_on_talk,
        brighten_on_talk: None,
        dim_when_silent: None,
        blink: if blinks { defaults.blink } else { None },
        scream: None,
        pixel_art: false,
        bounce_on_mood: false,
        squish_on_blink: None,
        light: None,
        outline: None,
        shadow: None,
        aura: None,
        screen: None,
        hatch: None,
    };
    let mut archive = finish(name, drafts, images, effects)?;
    archive.manifest.expressions = expressions;
    archive.manifest.toggles = toggles;
    archive.manifest.validate()?;
    Ok(Imported {
        archive,
        warnings: warnings.into_vec(),
    })
}

/// The sprites in the order PNGTuber Plus adds them: by their key as a number.
fn read_sprites(root: &Map<String, Value>) -> Result<Vec<Sprite<'_>>, ImportError> {
    let mut keyed: Vec<(&String, &Map<String, Value>)> = Vec::with_capacity(root.len());
    for (key, value) in root {
        let Some(fields) = value.as_object() else {
            return Err(ImportError::BadPngtuberPlus(
                "a sprite is not an object".into(),
            ));
        };
        keyed.push((key, fields));
    }
    keyed.sort_by(|a, b| {
        let number = |k: &str| k.parse::<u64>().ok();
        number(a.0).cmp(&number(b.0)).then_with(|| a.0.cmp(b.0))
    });
    let mut out = Vec::with_capacity(keyed.len());
    for (key, fields) in keyed {
        let id = fields
            .get("identification")
            .and_then(Value::as_f64)
            .ok_or_else(|| ImportError::BadPngtuberPlus(format!("sprite {key} has no number")))?;
        let parent = fields.get("parentId").and_then(Value::as_f64);
        let path = fields.get("path").and_then(Value::as_str).unwrap_or("");
        out.push(Sprite {
            id: id as i64,
            parent: parent.map(|p| p as i64),
            name: stem(path).unwrap_or(key).chars().take(100).collect(),
            fields,
        });
    }
    if out.is_empty() {
        return Err(ImportError::NothingToShow);
    }
    Ok(out)
}

/// Refuses parents that lead back to the sprite itself, or chains deeper than [`MAX_DEPTH`]:
/// such sprites would never reach the top and quietly go missing.
fn refuse_loops(sprites: &[Sprite<'_>]) -> Result<(), ImportError> {
    let parents: HashMap<i64, Option<i64>> = sprites.iter().map(|s| (s.id, s.parent)).collect();
    for sprite in sprites {
        let mut at = sprite.parent;
        let mut steps = 0;
        while let Some(id) = at {
            steps += 1;
            if id == sprite.id || steps > MAX_DEPTH {
                return Err(ImportError::BadPngtuberPlus(
                    "the sprites are linked in a loop".into(),
                ));
            }
            at = parents.get(&id).copied().flatten();
        }
    }
    Ok(())
}

/// The file name without folders or extension: `user://me/hat.png` gives `hat`.
fn stem(path: &str) -> Option<&str> {
    let file = path.rsplit(['/', '\\']).next()?;
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s).trim();
    (!stem.is_empty()).then_some(stem)
}

/// Reads Godot's text form of a 2D vector, `Vector2(-55, 433.5)`.
fn vector2(text: &str) -> Option<(f64, f64)> {
    let inner = text.trim().strip_prefix("Vector2")?.trim_start();
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let (x, y) = inner.split_once(',')?;
    let (x, y) = (x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Which of the ten costumes show the sprite; a list that cannot be read shows it in all.
fn costumes(sprite: &Sprite<'_>) -> Vec<bool> {
    let all = vec![true; COSTUMES];
    let Some(text) = sprite.fields.get("costumeLayers").and_then(Value::as_str) else {
        return all;
    };
    let Some(inner) = text
        .trim()
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
    else {
        return all;
    };
    let shown: Option<Vec<bool>> = inner
        .split(',')
        .map(|v| v.trim().parse::<f64>().ok().map(|n| n != 0.0))
        .collect();
    match shown {
        Some(list) if !list.is_empty() => list.into_iter().take(COSTUMES).collect(),
        _ => all,
    }
}

/// `showTalk` and `showBlink`: 0 always, 1 only in the resting state, 2 only in the other.
fn shown_when(sprite: &Sprite<'_>, key: &str) -> Visibility {
    match sprite.num(key) as i64 {
        1 => Visibility::Closed,
        2 => Visibility::Open,
        _ => Visibility::Any,
    }
}

/// `showBlink` counts the other way round: 1 is eyes open, 2 is a blink.
fn eyes(sprite: &Sprite<'_>) -> Visibility {
    match shown_when(sprite, "showBlink") {
        Visibility::Closed => Visibility::Open,
        Visibility::Open => Visibility::Closed,
        Visibility::Any => Visibility::Any,
    }
}

struct Builder<'s, 'w> {
    sprites: &'s [Sprite<'s>],
    warnings: &'w mut Warnings,
    drafts: Vec<Draft>,
    images: BTreeMap<String, Vec<u8>>,
    /// Pictures already stored, by their base64 text, so copies share one file.
    stored: HashMap<&'s str, StoredPicture>,
    done: HashSet<usize>,
    /// Every part added, with whether it shows in each costume.
    shown_in: Vec<(String, Vec<bool>)>,
    /// Parts that a key showed and hid, with the key.
    toggle_roots: Vec<(String, String)>,
}

impl<'s> Builder<'s, '_> {
    /// Adds the sprite at `index` and everything under it, parents first.
    fn add(
        &mut self,
        index: usize,
        parent: Option<(String, i32)>,
        depth: usize,
    ) -> Result<(), ImportError> {
        let sprites = self.sprites;
        let sprite = &sprites[index];
        if depth > MAX_DEPTH || !self.done.insert(index) {
            return Err(ImportError::BadPngtuberPlus(
                "the sprites are linked in a loop".into(),
            ));
        }
        let shown = costumes(sprite);
        if shown.iter().all(|s| !s) {
            return Ok(()); // In no costume: never seen, and neither are its children.
        }
        self.note_quirks(sprite);
        let pos = sprite.vec2("pos")?;
        let offset = sprite.vec2("offset")?;
        let z = parent
            .as_ref()
            .map_or(0, |p| p.1)
            .saturating_add(sprite.num("zindex") as i32);
        let picture = self.picture(sprite)?;
        let sheet = picture.as_ref().and_then(|_| sheet(sprite));
        if picture.is_some() && sheet.is_none() && sprite.num("frames") > 1.0 {
            // More frames than a sheet can hold: the picture is shown whole.
            self.warnings
                .add(WarningCode::AnimationIgnored, &sprite.name);
        }
        let id = format!("p{}", self.drafts.len() + 1);
        let (image, size, pivot) = match picture {
            Some(StoredPicture { path, size: (w, h) }) => {
                // A sprite sheet is placed by one frame.
                let w = sheet.map_or(w, |s| (w / s.columns).max(1));
                let pivot = (f64::from(w) / 2.0 - offset.0, f64::from(h) / 2.0 - offset.1);
                (Some(path), Some((w, h)), pivot)
            }
            None => (None, None, (0.0, 0.0)),
        };
        let part = Part {
            id: id.clone(),
            name: sprite.name.clone(),
            parent: parent.as_ref().map(|p| p.0.clone()),
            image,
            x: round2(pos.0) as f32,
            y: round2(pos.1) as f32,
            pivot_x: round2(pivot.0) as f32,
            pivot_y: round2(pivot.1) as f32,
            rotation_deg: 0.0,
            scale: 1.0,
            z,
            mouth: shown_when(sprite, "showTalk"),
            eyes: eyes(sprite),
            mic: Visibility::Any,
            sound: Visibility::Any,
            scream: Visibility::Any,
            wobble: wobble(sprite),
            hop: None,
            spin: None,
            rock: None,
            breathe: None,
            drag: crate::drag::with_limits(
                crate::drag::of(
                    sprite.num("drag"),
                    sprite.num("stretchAmount"),
                    sprite.num("rotDrag"),
                    1.0,
                ),
                sprite
                    .fields
                    .get("rLimitMin")
                    .and_then(Value::as_f64)
                    .unwrap_or(-180.0),
                sprite
                    .fields
                    .get("rLimitMax")
                    .and_then(Value::as_f64)
                    .unwrap_or(180.0),
            ),
            flip_x: false,
            flip_y: false,
            opacity: 1.0,
            blend: fluxtuber_format::Blend::Normal,
            // Plus draws a clipped sprite only inside its parent.
            clip: sprite.flag("clipped") && parent.is_some(),
            ignore_bounce: sprite.flag("ignoreBounce"),
            tint: None,
            rainbow_ms: None,
            sheet,
            vowel: None,
            hit: None,
            bend: None,
            look: None,
            twist: None,
            normal_map: None,
            clip_invert: false,
            clip_to: Vec::new(),
        };
        if let Some(key) = toggles::key_of(sprite.fields.get("toggle").and_then(Value::as_str)) {
            self.toggle_roots.push((id.clone(), key));
        }
        self.drafts.push(Draft { part, size });
        self.shown_in.push((id.clone(), shown));
        let children: Vec<usize> = sprites
            .iter()
            .enumerate()
            .filter(|(i, s)| *i != index && s.parent == Some(sprite.id))
            .map(|(i, _)| i)
            .collect();
        for child in children {
            self.add(child, Some((id.clone(), z)), depth + 1)?;
        }
        Ok(())
    }

    fn note_quirks(&mut self, sprite: &Sprite<'_>) {
        // A clipped sprite comes along as `clip`, except at the top, where there is nothing to
        // clip to.
        if sprite.flag("clipped") && sprite.parent.is_none() {
            self.warnings.add(WarningCode::MasksIgnored, &sprite.name);
        }
        let kind = sprite.fields.get("type").and_then(Value::as_str);
        if kind.is_some_and(|k| k != "sprite") {
            self.warnings
                .add(WarningCode::SpecialPartSimplified, &sprite.name);
        }
    }

    /// The archive path and size of the sprite's picture, or `None` when it has none.
    fn picture(&mut self, sprite: &Sprite<'s>) -> Result<Option<StoredPicture>, ImportError> {
        let Some(text) = sprite.fields.get("imageData").and_then(Value::as_str) else {
            return Ok(None);
        };
        if let Some(known) = self.stored.get(text) {
            return Ok(Some(known.clone()));
        }
        if text.len() / 4 * 3 > MAX_IMAGE_BYTES {
            return Err(ImportError::TooLarge(format!("{} is too big", sprite.name)));
        }
        let Some(bytes) = base64(text) else {
            return Err(bad(&sprite.name, "imageData"));
        };
        let Some(size) = png::size(&bytes) else {
            self.warnings.add(WarningCode::PictureNotPng, &sprite.name);
            return Ok(None);
        };
        let path = format!("images/plus-{}.png", self.stored.len() + 1);
        self.images.insert(path.clone(), bytes);
        let stored = StoredPicture { path, size };
        self.stored.insert(text, stored.clone());
        Ok(Some(stored))
    }
}

/// A sprite sheet: `frames` pictures side by side. `animSpeed` 0 stands on the first frame;
/// otherwise a frame lasts `360 / animSpeed` ticks of 60 a second, as whole ticks.
fn sheet(sprite: &Sprite<'_>) -> Option<Sheet> {
    let frames = sprite.num("frames");
    if !(frames > 1.0 && frames <= f64::from(MAX_SHEET_SIDE)) {
        return None;
    }
    let columns = frames as u32;
    let speed = sprite.num("animSpeed");
    let fps = if speed > 0.0 {
        let ticks = (360.0 / speed.max(1.0)).floor().max(1.0);
        (60.0 / ticks).min(f64::from(MAX_SHEET_FPS)) as f32
    } else {
        0.0
    };
    Some(Sheet {
        columns,
        rows: 1,
        fps,
        once: false,
        restart: false,
        frame: 0,
    })
}

/// The sway, turned from per-frame numbers into cycles per second.
fn wobble(sprite: &Sprite<'_>) -> Option<Wobble> {
    let axis = |amp: f64, freq: f64| {
        let hz = (freq * FRAMES_PER_SECOND / TAU).abs();
        if amp == 0.0 || hz == 0.0 || !amp.is_finite() || !hz.is_finite() {
            (0.0, 0.0)
        } else {
            (round2(amp.abs()), (hz * 1000.0).round() / 1000.0)
        }
    };
    let (x_amp, x_freq) = axis(sprite.num("xAmp"), sprite.num("xFrq"));
    let (y_amp, y_freq) = axis(sprite.num("yAmp"), sprite.num("yFrq"));
    (x_amp > 0.0 || y_amp > 0.0).then_some(Wobble {
        x_amp: x_amp as f32,
        x_freq: x_freq as f32,
        y_amp: y_amp as f32,
        y_freq: y_freq as f32,
    })
}

/// Standard base64 with optional `=` padding. `None` for anything else.
pub(crate) fn base64(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(u32::from(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        }))
    }
    let data = text.trim().trim_end_matches('=').as_bytes();
    if data.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(data.len() / 4 * 3 + 2);
    for chunk in data.chunks(4) {
        let mut bits = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            bits |= value(c)? << (18 - 6 * i);
        }
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_reads_padded_and_unpadded_text() {
        assert_eq!(base64("TWFu").as_deref(), Some(&b"Man"[..]));
        assert_eq!(base64("TWE=").as_deref(), Some(&b"Ma"[..]));
        assert_eq!(base64("TQ==").as_deref(), Some(&b"M"[..]));
        assert_eq!(base64("TQ").as_deref(), Some(&b"M"[..]));
        assert_eq!(base64("").as_deref(), Some(&b""[..]));
        assert_eq!(base64("T"), None);
        assert_eq!(base64("TW!u"), None);
    }

    #[test]
    fn vectors_and_names_are_read_strictly() {
        assert_eq!(vector2("Vector2(-55, 433.5)"), Some((-55.0, 433.5)));
        assert_eq!(vector2(" Vector2 (1,2) "), Some((1.0, 2.0)));
        assert_eq!(vector2("Vector2(1, nan)"), None);
        assert_eq!(vector2("Vector3(1, 2, 3)"), None);
        assert_eq!(vector2("(1, 2)"), None);
        assert_eq!(stem("user://me/hat_2.png"), Some("hat_2"));
        assert_eq!(stem("C:\\art\\Face.PNG"), Some("Face"));
        assert_eq!(stem(""), None);
    }

    #[test]
    fn only_saves_are_recognised() {
        assert!(looks_like_pngtuber_plus(
            b" {\"0\": {\"costumeLayers\": \"[1]\", \"identification\": 1}}"
        ));
        assert!(!looks_like_pngtuber_plus(b"[1, 2]"));
        assert!(!looks_like_pngtuber_plus(
            b"{\"format\": \"fluxtuber-avatar\"}"
        ));
    }
}
