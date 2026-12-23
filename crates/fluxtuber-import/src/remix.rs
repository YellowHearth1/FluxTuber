//! PNGTuber Remix (`.pngRemix`) to FluxTuber.
//!
//! Written from observing the file format and the program's documented behaviour; no Remix code
//! is used. A `.pngRemix` file is a 32-bit length followed by one Godot `Dictionary` (see
//! [`crate::godot`]). Its `sprites_array` lists parts with `sprite_id`, `parent_id` (0 = top
//! level), `image_id` and `states`; `image_manager_data` holds the PNG of each image id.
//!
//! How Remix places a part, in its parent's frame: the part's origin sits at `position`, it is
//! rotated (radians, clockwise) and scaled around that origin, and its picture is drawn centred
//! at `offset` from the origin. Children hang from `parent.offset + child.position`. FluxTuber
//! puts the pivot exactly on that origin, so the pivot inside the picture is
//! `(width / 2 - offset.x, height / 2 - offset.y)`. Draw order is the sum of `z_index` values
//! down the tree; ties keep tree order, as in Godot.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

use fluxtuber_format::{
    Blink, Bounce, BounceKind, Effects, Expression, Part, Sheet, Visibility, Wobble,
};

use crate::Imported;
use crate::error::{ImportError, WarningCode, Warnings};
use crate::godot::{self, Variant};
use crate::png;
use crate::rig::{Draft, StoredPicture, finish, round2};

mod look;
mod rainbow;
mod sheet;
mod spin;

/// Frames per second Remix assumes when `should_delta` is off and movement counts frames.
const REMIX_FRAMES_PER_SECOND: f64 = 60.0;

/// Upper limit for an imported jump, so a wild physics setting cannot throw the avatar off screen.
const MAX_IMPORTED_JUMP_PX: f64 = 200.0;

/// Longest imported jump in milliseconds.
const MAX_IMPORTED_JUMP_MS: f64 = 2000.0;

/// True when the bytes look like a `.pngRemix` file: a length that fits and a dictionary header.
pub fn looks_like_remix(bytes: &[u8]) -> bool {
    let Some(len) = bytes
        .get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    else {
        return false;
    };
    let header = bytes
        .get(4..8)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    (len as usize).saturating_add(4) <= bytes.len() && header.is_some_and(|h| h & 0xFF == 27)
}

/// One Remix sprite with the values the importer uses.
struct Sprite<'a> {
    id: i64,
    parent: i64,
    name: String,
    image_id: i64,
    kind: &'a str,
    flip_h: bool,
    flip_v: bool,
    quarter_turns: i64,
    state: &'a Variant,
    /// Every state of the sprite; the first is `state`.
    states: &'a [Variant],
}

/// Converts a `.pngRemix` file. `name` becomes the avatar name, usually the file name.
pub fn import(bytes: &[u8], name: &str) -> Result<Imported, ImportError> {
    if !looks_like_remix(bytes) {
        return Err(ImportError::BadRemix(
            "the file does not start like a .pngRemix".into(),
        ));
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let (root, _) = godot::decode(&bytes[4..4 + len])?;
    let mut warnings = Warnings::default();
    let sprites = read_sprites(&root, &mut warnings)?;
    let pictures = read_pictures(&root);
    let delta_time = root
        .get("settings_dict")
        .and_then(|s| s.get("should_delta"))
        .and_then(Variant::as_bool)
        .unwrap_or(true);

    let mut builder = Builder {
        sprites: &sprites,
        pictures: &pictures,
        delta_time,
        warnings: &mut warnings,
        drafts: Vec::new(),
        images: BTreeMap::new(),
        image_paths: HashMap::new(),
        done: HashSet::new(),
        first_index: HashMap::new(),
        shown_in: Vec::new(),
    };
    for (index, sprite) in sprites.iter().enumerate() {
        builder.first_index.entry(sprite.id).or_insert(index);
    }
    let known: HashSet<i64> = sprites.iter().map(|s| s.id).collect();
    for (index, sprite) in sprites.iter().enumerate() {
        let top = sprite.parent == 0 || !known.contains(&sprite.parent);
        if top {
            if sprite.parent != 0 {
                builder.warnings.add(WarningCode::OrphanMoved, &sprite.name);
            }
            builder.add(index, None, 0)?;
        }
    }
    let expressions = state_expressions(&builder.shown_in);
    let (drafts, images) = (builder.drafts, builder.images);
    let effects = read_effects(&root);
    let mut archive = finish(name, drafts, images, effects)?;
    archive.manifest.expressions = expressions;
    archive.manifest.validate()?;
    Ok(Imported {
        archive,
        warnings: warnings.into_vec(),
    })
}

fn read_sprites<'a>(
    root: &'a Variant,
    warnings: &mut Warnings,
) -> Result<Vec<Sprite<'a>>, ImportError> {
    let Some(Variant::Array(list)) = root.get("sprites_array") else {
        return Err(ImportError::BadRemix("sprites_array is missing".into()));
    };
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let Some(Variant::Array(states)) = item.get("states") else {
            return Err(ImportError::BadRemix("a sprite has no states".into()));
        };
        let Some(state) = states.first() else {
            return Err(ImportError::BadRemix(
                "a sprite has an empty state list".into(),
            ));
        };
        let name = item
            .get("sprite_name")
            .and_then(Variant::as_str)
            .unwrap_or("")
            .to_owned();
        if states.len() > 1 {
            warnings.add(WarningCode::ExtraStatesIgnored, "");
        }
        let id = item.get("sprite_id").and_then(Variant::as_i64);
        let Some(id) = id else {
            return Err(ImportError::BadRemix("a sprite has no sprite_id".into()));
        };
        out.push(Sprite {
            id,
            parent: item.get("parent_id").and_then(Variant::as_i64).unwrap_or(0),
            name,
            image_id: item.get("image_id").and_then(Variant::as_i64).unwrap_or(0),
            kind: item
                .get("sprite_type")
                .and_then(Variant::as_str)
                .unwrap_or("Sprite2D"),
            flip_h: item
                .get("flipped_h")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
            flip_v: item
                .get("flipped_v")
                .and_then(Variant::as_bool)
                .unwrap_or(false),
            quarter_turns: item.get("rotated").and_then(Variant::as_i64).unwrap_or(0),
            state,
            states,
        });
    }
    Ok(out)
}

/// A picture from `image_manager_data`.
struct Picture<'a> {
    png: &'a [u8],
    name: &'a str,
    animated: bool,
}

fn read_pictures(root: &Variant) -> HashMap<i64, Picture<'_>> {
    let mut out = HashMap::new();
    let Some(Variant::Array(list)) = root.get("image_manager_data") else {
        return out;
    };
    for item in list {
        let (Some(id), Some(Variant::Bytes(png))) = (
            item.get("id").and_then(Variant::as_i64),
            item.get("runtime_texture"),
        ) else {
            continue;
        };
        let flag = |key| item.get(key).and_then(Variant::as_bool).unwrap_or(false);
        out.insert(
            id,
            Picture {
                png,
                name: item
                    .get("image_name")
                    .and_then(Variant::as_str)
                    .unwrap_or(""),
                animated: flag("is_apng") || flag("img_animated"),
            },
        );
    }
    out
}

struct Builder<'s, 'w> {
    sprites: &'s [Sprite<'s>],
    pictures: &'s HashMap<i64, Picture<'s>>,
    delta_time: bool,
    warnings: &'w mut Warnings,
    drafts: Vec<Draft>,
    images: BTreeMap<String, Vec<u8>>,
    image_paths: HashMap<i64, StoredPicture>,
    /// Sprites already added, by position in the file. Remix files can repeat a `sprite_id`
    /// when a part was copied, so the position, not the id, tells sprites apart.
    done: HashSet<usize>,
    /// First sprite with each id; children hang from that one.
    first_index: HashMap<i64, usize>,
    /// Every part added, with whether its own sprite is visible in each Remix state.
    shown_in: Vec<(String, Vec<bool>)>,
}

/// Whether a sprite itself is visible in each of its states.
fn visible_in(sprite: &Sprite<'_>) -> Vec<bool> {
    sprite
        .states
        .iter()
        .map(|s| s.get("visible").and_then(Variant::as_bool).unwrap_or(true))
        .collect()
}

/// Remix states after the first, as FluxTuber expressions named `state-2`, `state-3` and so on.
fn state_expressions(shown_in: &[(String, Vec<bool>)]) -> Vec<Expression> {
    visibility_expressions(shown_in, |k| format!("state-{}", k + 1))
}

/// States after the first (Remix states, PNGTuber Plus costumes) as FluxTuber expressions:
/// which parts each one hides and which parts appear only in it. `name` names state `k`,
/// counted from 0. A part with fewer states keeps its first state's look. States that change
/// no part's visibility, or change it exactly like an earlier state, give no expression.
pub(crate) fn visibility_expressions(
    shown_in: &[(String, Vec<bool>)],
    name: impl Fn(usize) -> String,
) -> Vec<Expression> {
    let states = shown_in.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    let at = |v: &[bool], i: usize| v.get(i).or(v.first()).copied().unwrap_or(true);
    let mut out: Vec<Expression> = Vec::new();
    for k in 1..states {
        let mut hide = Vec::new();
        let mut show = Vec::new();
        for (id, v) in shown_in {
            match (at(v, 0), at(v, k)) {
                (true, false) => hide.push(id.clone()),
                (false, true) => show.push(id.clone()),
                _ => {}
            }
        }
        let empty = hide.is_empty() && show.is_empty();
        let seen = out.iter().any(|e| e.hide == hide && e.show == show);
        if empty || seen {
            continue;
        }
        out.push(Expression {
            name: name(k),
            hide,
            show,
            ..Expression::default()
        });
        if out.len() == fluxtuber_format::expression::MAX_EXPRESSIONS {
            break;
        }
    }
    out
}

/// Where a child hangs in its parent's frame, the parent's draw order, and the rainbow it
/// passes on to its children.
#[derive(Clone)]
struct ParentInfo {
    id: String,
    offset: (f64, f64),
    z: i32,
    rainbow_ms: Option<u32>,
    /// Remix's `colored` of this sprite and those above it, laid over each other.
    color: look::Rgba,
}

impl Builder<'_, '_> {
    /// Adds the sprite at `index` and everything under it, parents first.
    fn add(
        &mut self,
        index: usize,
        parent: Option<ParentInfo>,
        depth: usize,
    ) -> Result<(), ImportError> {
        let sprite = &self.sprites[index];
        // A sprite seen twice means the parent links loop; Remix itself would never save that.
        if depth > godot::MAX_DEPTH || !self.done.insert(index) {
            return Err(ImportError::BadRemix(
                "the parts are linked in a loop".into(),
            ));
        }
        let st = sprite.state;
        let visible = visible_in(sprite);
        if visible.iter().all(|v| !v) {
            return Ok(()); // Hidden in every state: the part and its children are never shown.
        }
        let num = |key: &str| st.get(key).and_then(Variant::as_f64).unwrap_or(0.0);
        let pair = |key: &str| st.get(key).and_then(Variant::as_vec2).unwrap_or((0.0, 0.0));
        let position = pair("position");
        let offset = pair("offset");
        let (sx, sy) = st
            .get("scale")
            .and_then(Variant::as_vec2)
            .unwrap_or((1.0, 1.0));
        let z = parent
            .as_ref()
            .map_or(0, |p| p.z)
            .saturating_add(num("z_index") as i32);

        self.note_quirks(sprite, sx, sy);
        let picture = self.picture(sprite)?;
        let sheet = picture.as_ref().and_then(|_| self.sheet(sprite));
        let (x, y) = match &parent {
            Some(p) => (p.offset.0 + position.0, p.offset.1 + position.1),
            None => position,
        };
        let id = format!("p{}", self.drafts.len() + 1);
        let (own_rainbow, passes_on) = rainbow::of(st);
        let color = look::mix(
            parent.as_ref().map_or(look::PLAIN, |p| p.color),
            look::color(st, "colored"),
        );
        let (tint, opacity) = look::tint_and_opacity(look::mix(color, look::color(st, "tint")));
        let (blend, blend_lost) = look::blend(st);
        if blend_lost {
            self.warnings
                .add(WarningCode::BlendModeIgnored, &sprite.name);
        }
        let rainbow_ms = own_rainbow.or(parent.as_ref().and_then(|p| p.rainbow_ms));
        let (image, size, pivot) = match picture {
            Some(StoredPicture { path, size: (w, h) }) => {
                // A sprite sheet is placed by one frame, as Remix draws it.
                let (w, h) = match sheet {
                    Some(s) => ((w / s.columns).max(1), (h / s.rows).max(1)),
                    None => (w, h),
                };
                let pivot = (f64::from(w) / 2.0 - offset.0, f64::from(h) / 2.0 - offset.1);
                (Some(path), Some((w, h)), pivot)
            }
            None => (None, None, (0.0, 0.0)),
        };
        let part = Part {
            id: id.clone(),
            name: sprite.name.chars().take(100).collect(),
            parent: parent.as_ref().map(|p| p.id.clone()),
            image,
            x: round2(x) as f32,
            y: round2(y) as f32,
            pivot_x: round2(pivot.0) as f32,
            pivot_y: round2(pivot.1) as f32,
            rotation_deg: round2(num("rotation").to_degrees()) as f32,
            scale: round2(((sx.abs() + sy.abs()) / 2.0).max(0.01)) as f32,
            z,
            mouth: visibility(st, "should_talk", "open_mouth"),
            eyes: visibility(st, "should_blink", "open_eyes"),
            wobble: self.wobble(st),
            hop: None,
            spin: spin::of(st),
            breathe: None,
            flip_x: sprite.flip_h,
            flip_y: sprite.flip_v,
            opacity,
            blend,
            ignore_bounce: false,
            tint,
            rainbow_ms,
            sheet,
            mic: Visibility::Any,
            sound: Visibility::Any,
            scream: Visibility::Any,
        };
        self.drafts.push(Draft { part, size });
        self.shown_in.push((id.clone(), visible));
        let me = ParentInfo {
            id,
            offset,
            z,
            rainbow_ms: if passes_on { own_rainbow } else { None }
                .or(parent.as_ref().and_then(|p| p.rainbow_ms)),
            color,
        };
        let parent_of_children = self.first_index.get(&sprite.id) == Some(&index);
        let children: Vec<usize> = if parent_of_children {
            self.sprites
                .iter()
                .enumerate()
                .filter(|(_, s)| s.parent == sprite.id)
                .map(|(i, _)| i)
                .collect()
        } else {
            Vec::new()
        };
        for child in children {
            self.add(child, Some(me.clone()), depth + 1)?;
        }
        Ok(())
    }

    fn note_quirks(&mut self, sprite: &Sprite<'_>, sx: f64, sy: f64) {
        let st = sprite.state;
        let flag = |key| st.get(key).and_then(Variant::as_bool).unwrap_or(false);
        if flag("flip_sprite_h") || flag("flip_sprite_v") || sx < 0.0 || sy < 0.0 {
            self.warnings
                .add(WarningCode::MirroredChildrenIgnored, &sprite.name);
        }
        if (sx.abs() - sy.abs()).abs() > 0.01 {
            self.warnings
                .add(WarningCode::StretchAveraged, &sprite.name);
        }
        if sprite.quarter_turns.rem_euclid(4) != 0 {
            self.warnings
                .add(WarningCode::QuarterTurnIgnored, &sprite.name);
        }
        if sprite.kind != "Sprite2D" {
            self.warnings
                .add(WarningCode::SpecialPartSimplified, &sprite.name);
        }
    }

    /// The sprite's sheet, if its picture is one; see [`sheet::of`].
    fn sheet(&mut self, sprite: &Sprite<'_>) -> Option<Sheet> {
        let (sheet, simplified) = sheet::of(sprite.state);
        if simplified {
            self.warnings
                .add(WarningCode::AnimationIgnored, &sprite.name);
        }
        sheet
    }

    /// The archive path and size of the sprite's picture, or `None` for a folder.
    fn picture(&mut self, sprite: &Sprite<'_>) -> Result<Option<StoredPicture>, ImportError> {
        let st = sprite.state;
        let is_folder = st.get("folder").and_then(Variant::as_bool).unwrap_or(false);
        if is_folder || sprite.image_id == 0 {
            return Ok(None);
        }
        if let Some(known) = self.image_paths.get(&sprite.image_id) {
            return Ok(Some(known.clone()));
        }
        let Some(picture) = self.pictures.get(&sprite.image_id) else {
            return Err(ImportError::MissingPicture(sprite.name.clone()));
        };
        if picture.animated {
            self.warnings
                .add(WarningCode::AnimationIgnored, picture.name);
        }
        let Some(size) = png::size(picture.png) else {
            self.warnings.add(WarningCode::PictureNotPng, picture.name);
            return Ok(None);
        };
        let path = format!("images/remix-{}.png", self.image_paths.len() + 1);
        self.images.insert(path.clone(), picture.png.to_vec());
        let stored = StoredPicture { path, size };
        self.image_paths.insert(sprite.image_id, stored.clone());
        Ok(Some(stored))
    }

    /// Remix sways a part by `sin(time * frequency) * amplitude` on each axis.
    fn wobble(&self, st: &Variant) -> Option<Wobble> {
        let num = |key: &str| st.get(key).and_then(Variant::as_f64).unwrap_or(0.0);
        let ticks_per_second = if self.delta_time {
            1.0
        } else {
            REMIX_FRAMES_PER_SECOND
        };
        let axis = |amp: f64, freq: f64| {
            let hz = (freq * ticks_per_second / TAU).abs();
            if amp == 0.0 || hz == 0.0 {
                (0.0, 0.0)
            } else {
                (round2(amp.abs()), (hz * 1000.0).round() / 1000.0)
            }
        };
        let (x_amp, x_freq) = axis(num("xAmp"), num("xFrq"));
        let (y_amp, y_freq) = axis(num("yAmp"), num("yFrq"));
        (x_amp > 0.0 || y_amp > 0.0).then_some(Wobble {
            x_amp: x_amp as f32,
            x_freq: x_freq as f32,
            y_amp: y_amp as f32,
            y_freq: y_freq as f32,
        })
    }
}

fn visibility(st: &Variant, follows: &str, open: &str) -> Visibility {
    let flag = |key| st.get(key).and_then(Variant::as_bool);
    match (flag(follows).unwrap_or(false), flag(open).unwrap_or(true)) {
        (false, _) => Visibility::Any,
        (true, true) => Visibility::Open,
        (true, false) => Visibility::Closed,
    }
}

/// Whole-avatar movement. Remix's "Bouncy" talking animation throws the avatar up with speed
/// `bounce_energy` against `bounce_gravity`, so the jump is `energy² / (2 · gravity)` pixels high
/// and lasts `2 · energy / gravity` seconds.
fn read_effects(root: &Variant) -> Effects {
    let settings = root.get("settings_dict");
    let first_state = match settings.and_then(|s| s.get("states")) {
        Some(Variant::Array(states)) => states.first(),
        _ => None,
    };
    let bounce = first_state.and_then(|state| {
        let anim = state.get("current_mo_anim").and_then(Variant::as_str)?;
        if !anim.contains("Bounc") {
            return None;
        }
        let params = state.get("state_param_mo")?;
        let energy = params.get("bounce_energy").and_then(Variant::as_f64)?;
        let gravity = params.get("bounce_gravity").and_then(Variant::as_f64)?;
        (energy > 0.0 && gravity > 0.0).then(|| Bounce {
            height_px: round2((energy * energy / (2.0 * gravity)).min(MAX_IMPORTED_JUMP_PX)) as f32,
            duration_ms: (2000.0 * energy / gravity).clamp(100.0, MAX_IMPORTED_JUMP_MS) as u32,
            kind: BounceKind::Start,
        })
    });
    let darken = settings
        .and_then(|s| s.get("darken"))
        .and_then(Variant::as_bool)
        .unwrap_or(false);
    let dim = darken
        .then(|| settings.and_then(|s| s.get("dim_color")))
        .flatten()
        .and_then(|c| match c {
            Variant::Color([r, g, b, _]) => {
                Some(round2(f64::from(r + g + b) / 3.0).clamp(0.0, 1.0) as f32)
            }
            _ => None,
        });
    Effects {
        bounce_on_talk: bounce,
        brighten_on_talk: None,
        dim_when_silent: dim,
        scream: None,
        pixel_art: false,
        bounce_on_mood: false,
        squish_on_blink: first_state.and_then(squish),
        blink: Some(Blink {
            interval_ms: 4000,
            duration_ms: 150,
        }),
    }
}

/// Remix's squash on blinking: the avatar's height drops to 1 / `squish_amount`, rises to
/// `squish_amount` and settles back, so the share is how far that amount is from 1.
fn squish(state: &Variant) -> Option<f32> {
    if !state
        .get("should_squish")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let amount = state.get("squish_amount").and_then(Variant::as_f64)?;
    let share = if amount >= 1.0 {
        amount - 1.0
    } else {
        1.0 / amount - 1.0
    };
    (share.is_finite() && share >= 0.01).then(|| {
        (share.min(f64::from(fluxtuber_format::manifest::MAX_SQUISH)) * 100.0).round() as f32
            / 100.0
    })
}

#[cfg(test)]
mod state_tests {
    use super::state_expressions;

    #[test]
    fn a_squash_on_blinking_keeps_its_strength() {
        use super::{Variant, squish};
        let state = |on: bool, amount: f64| {
            Variant::Dictionary(vec![
                (Variant::String("should_squish".into()), Variant::Bool(on)),
                (
                    Variant::String("squish_amount".into()),
                    Variant::Float(amount),
                ),
            ])
        };
        assert_eq!(squish(&state(true, 1.2)), Some(0.2));
        assert_eq!(
            squish(&state(true, 0.8)),
            Some(0.25),
            "below one squeezes the other way first"
        );
        assert_eq!(
            squish(&state(true, 3.0)),
            Some(0.5),
            "at most half the height"
        );
        assert_eq!(squish(&state(true, 1.0)), None);
        assert_eq!(squish(&state(false, 1.2)), None);
    }

    #[test]
    fn other_states_become_expressions_of_what_shows() {
        let parts = vec![
            ("p1".to_owned(), vec![true, true, true]),
            ("p2".to_owned(), vec![true, false, true]),
            ("p3".to_owned(), vec![false, true, false]),
            // Only one state: it keeps its look in the others.
            ("p4".to_owned(), vec![false]),
        ];
        let e = state_expressions(&parts);
        assert_eq!(e.len(), 1, "state 3 looks like state 1");
        assert_eq!(e[0].name, "state-2");
        assert_eq!(
            (e[0].hide.clone(), e[0].show.clone()),
            (vec!["p2".into()], vec!["p3".into()])
        );
        assert!(state_expressions(&[("p".into(), vec![true])]).is_empty());
    }
}
