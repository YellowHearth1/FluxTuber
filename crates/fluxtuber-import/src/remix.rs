//! PNGTuber Remix (`.pngRemix`) to FluxTuber.
//!
//! Written from observing the file format and the program's documented behaviour; no Remix code
//! is used. A `.pngRemix` file is a 32-bit length followed by one Godot `Dictionary` (see
//! [`crate::godot`]). Its `sprites_array` lists parts with `sprite_id`, `parent_id` (0 = top
//! level), `image_id` and `states`; `image_manager_data` holds the PNG of each image id. Files
//! from older Remix versions (no `version` key) keep each sprite's PNG in its own `img`
//! instead, as bytes or, older still, as base64 text; such a picture gets the id
//! `-(position + 1)`, which no image id uses.
//!
//! How Remix places a part, in its parent's frame: the part's origin sits at `position`, it is
//! rotated (radians, clockwise) and scaled around that origin, and its picture is drawn centred
//! at `offset` from the origin. Children hang from `parent.offset + child.position`. FluxTuber
//! puts the pivot exactly on that origin, so the pivot inside the picture is
//! `(width / 2 - offset.x, height / 2 - offset.y)`. Draw order is the sum of `z_index` values
//! down the tree; ties keep tree order, as in Godot.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::TAU;

use fluxtuber_format::expression::{Expression, MAX_EXPRESSIONS};
use fluxtuber_format::{AvatarBody, Light, Manifest, Part, Sheet, Visibility, Wobble};

use crate::Imported;
use crate::error::{ImportError, WarningCode, Warnings};
use crate::godot::{self, Variant};
use crate::png;
use crate::rig::{Draft, StoredPicture, finish, round2};

mod appendage;
mod drag;
mod effects;
mod follow;
mod hit;
mod light;
mod lips;
mod look;
mod rainbow;
mod read;
mod rock;
mod sheet;
mod spin;
mod states;
mod twist;

use read::{Picture, Sprite, read_pictures, read_sprites};
use states::state_expressions;
pub(crate) use states::visibility_expressions;

/// Frames per second Remix assumes when `should_delta` is off and movement counts frames.
const REMIX_FRAMES_PER_SECOND: f64 = 60.0;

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
        moved_in: Vec::new(),
        part_of_sprite: HashMap::new(),
        tied: Vec::new(),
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
    let expressions = state_expressions(&builder.shown_in, &builder.moved_in);
    builder.tie_appendages();
    let (drafts, images) = (builder.drafts, builder.images);
    let effects = effects::read(&root);
    // Where the first top-level part was in Remix, to move the light onto the canvas with it.
    let before = drafts
        .iter()
        .find(|d| d.part.parent.is_none())
        .map(|d| (d.part.id.clone(), d.part.x, d.part.y));
    let mut archive = finish(name, drafts, images, effects)?;
    archive.manifest.expressions = expressions;
    if let Some((id, x, y)) = before
        && let AvatarBody::Rig(rig) = &archive.manifest.avatar
        && let Some(now) = rig.parts.iter().find(|p| p.id == id)
    {
        let (dx, dy) = (now.x - x, now.y - y);
        let lights: Vec<Option<Light>> = light::per_state(&root)
            .iter()
            .map(|l| l.as_ref().map(|l| light::moved(l, dx, dy)))
            .collect();
        put_lights(&mut archive.manifest, &lights, &mut warnings);
    }
    archive.manifest.validate()?;
    Ok(Imported {
        archive,
        warnings: warnings.into_vec(),
    })
}

/// The first state's light as the avatar's, and each later state's own light, or none, on its
/// expression `state-N`: added when that state changes nothing else.
fn put_lights(manifest: &mut Manifest, lights: &[Option<Light>], warnings: &mut Warnings) {
    let Some(first) = lights.first() else {
        return;
    };
    manifest.effects.light = first.clone();
    for (k, light) in lights.iter().enumerate().skip(1) {
        if light == first {
            continue;
        }
        let name = format!("state-{}", k + 1);
        let at = manifest.expressions.iter().position(|e| e.name == name);
        let expression = match at {
            Some(i) => &mut manifest.expressions[i],
            None => {
                if manifest.expressions.len() >= MAX_EXPRESSIONS {
                    warnings.add(WarningCode::ExtraStatesIgnored, &name);
                    continue;
                }
                // Kept in the order of the states.
                let later = manifest
                    .expressions
                    .iter()
                    .position(|e| state_number(&e.name).is_some_and(|n| n > k + 1))
                    .unwrap_or(manifest.expressions.len());
                manifest.expressions.insert(
                    later,
                    Expression {
                        name,
                        ..Expression::default()
                    },
                );
                &mut manifest.expressions[later]
            }
        };
        expression.light = light.clone();
        expression.light_off = light.is_none();
    }
}

/// N of an expression named `state-N`.
fn state_number(name: &str) -> Option<usize> {
    name.strip_prefix("state-")?.parse().ok()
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
    /// How far each part's later states move it, for parts that some state moves.
    moved_in: Vec<(String, Vec<fluxtuber_format::expression::Nudge>)>,
    /// The first part made from each `sprite_id`, and appendages tied to a sprite by id.
    part_of_sprite: HashMap<i64, String>,
    tied: Vec<(String, i64)>,
}

/// Whether a sprite itself is visible in each of its states.
fn visible_in(sprite: &Sprite<'_>) -> Vec<bool> {
    sprite
        .states
        .iter()
        .map(|s| s.get("visible").and_then(Variant::as_bool).unwrap_or(true))
        .collect()
}

/// Where a child hangs in its parent's frame, the parent's draw order, and the rainbow it
/// passes on to its children.
#[derive(Clone)]
struct ParentInfo {
    id: String,
    offset: (f64, f64),
    z: i32,
    rainbow_ms: Option<u32>,
    /// Remix draws this sprite's children only where its picture is (`clip`).
    clips: bool,
    /// Remix's `colored` of this sprite and those above it, laid over each other.
    color: look::Rgba,
}

impl Builder<'_, '_> {
    /// Ties each appendage's far end to the part made from its anchor sprite, once every part
    /// is made; an anchor to itself or to a sprite that made no part is left out.
    fn tie_appendages(&mut self) {
        for (part_id, sprite_id) in std::mem::take(&mut self.tied) {
            let Some(end) = self
                .part_of_sprite
                .get(&sprite_id)
                .filter(|e| **e != part_id)
            else {
                continue;
            };
            let bend = self
                .drafts
                .iter_mut()
                .find(|d| d.part.id == part_id)
                .and_then(|d| d.part.bend.as_mut());
            if let Some(bend) = bend {
                bend.end_at = Some(end.clone());
            }
        }
    }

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
        let normal_map = self.normal_map(sprite, picture.as_ref());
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
        let appendage =
            (sprite.kind == "WiggleApp").then(|| appendage::of(st, self.ticks_per_second()));
        let (image, size, pivot) = match picture {
            Some(StoredPicture { path, size: (w, h) }) => {
                // A sprite sheet is placed by one frame, as Remix draws it.
                let (w, h) = match sheet {
                    Some(s) => ((w / s.columns).max(1), (h / s.rows).max(1)),
                    None => (w, h),
                };
                // An appendage's line starts at the sprite and runs along the picture's width;
                // any other sprite is drawn round its middle.
                let along = if appendage.is_some() {
                    0.0
                } else {
                    f64::from(w) / 2.0
                };
                let pivot = (along - offset.0, f64::from(h) / 2.0 - offset.1);
                (Some(path), Some((w, h)), pivot)
            }
            None => (None, None, (0.0, 0.0)),
        };
        // Remix stretches an appendage's picture to its line; FluxTuber scales it evenly.
        let mut stretch = 1.0;
        if let (Some(a), Some((w, h))) = (&appendage, size) {
            let (along, across) = (a.length / f64::from(w), a.width / f64::from(h));
            if along > 0.0 && across > 0.0 {
                stretch = (along + across) / 2.0;
                if (along - across).abs() > 0.05 * stretch {
                    self.warnings
                        .add(WarningCode::StretchAveraged, &sprite.name);
                }
            }
        }
        let (look, other_input) = follow::of(st, sprite.follows_new);
        if other_input {
            self.warnings
                .add(WarningCode::FollowInputIgnored, &sprite.name);
        }
        self.part_of_sprite.entry(sprite.id).or_insert(id.clone());
        if let Some(anchor) = appendage.as_ref().and_then(|a| a.anchor) {
            self.tied.push((id.clone(), anchor));
        }
        let part = Part {
            id: id.clone(),
            name: sprite.name.chars().take(100).collect(),
            parent: parent.as_ref().map(|p| p.id.clone()),
            image,
            x: round2(x) as f32,
            y: round2(y) as f32,
            pivot_x: round2(pivot.0) as f32,
            pivot_y: round2(pivot.1) as f32,
            rotation_deg: round2(
                num("rotation").to_degrees() + appendage.as_ref().map_or(0.0, |a| a.turn_deg),
            ) as f32,
            scale: round2(((sx.abs() + sy.abs()) / 2.0 * stretch).max(0.01)) as f32,
            z,
            mouth: visibility(st, "should_talk", "open_mouth"),
            eyes: visibility(st, "should_blink", "open_eyes"),
            wobble: self.wobble(st),
            hop: None,
            spin: spin::of(st),
            rock: rock::of(st, self.ticks_per_second()),
            breathe: None,
            drag: drag::of(st),
            clip: parent.as_ref().is_some_and(|p| p.clips),
            flip_x: sprite.flip_h,
            flip_y: sprite.flip_v,
            opacity,
            blend,
            ignore_bounce: false,
            tint,
            rainbow_ms,
            sheet,
            vowel: None,
            hit: hit::of(st),
            bend: appendage.as_ref().map(|a| a.bend.clone()),
            look,
            mic: Visibility::Any,
            sound: Visibility::Any,
            scream: Visibility::Any,
            twist: (sprite.kind == "Sprite2D")
                .then(|| twist::of(st, self.ticks_per_second()))
                .flatten(),
            normal_map,
            clip_invert: false,
            clip_to: Vec::new(),
        };
        let parent_of_children = self.first_index.get(&sprite.id) == Some(&index);
        let has_children = parent_of_children && self.sprites.iter().any(|s| s.parent == sprite.id);
        let before = self.drafts.len();
        self.push(
            part,
            size,
            &visible,
            sheet::lips(st),
            has_children,
            &sprite.name,
        );
        self.note_moves(before, sprite.states);
        let me = ParentInfo {
            id,
            offset,
            z,
            rainbow_ms: if passes_on { own_rainbow } else { None }
                .or(parent.as_ref().and_then(|p| p.rainbow_ms)),
            // Godot's clip modes: 1 clips the children and hides the sprite itself, 2 clips them
            // and draws it too. FluxTuber always draws it (reported for mode 1).
            clips: num("clip") >= 1.0,
            color,
        };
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
        if st.get("clip").and_then(Variant::as_f64) == Some(1.0) {
            self.warnings.add(WarningCode::MasksIgnored, &sprite.name);
        }
        // An appendage bends as in Remix unless it uses what bending does not have.
        let plain_appendage =
            sprite.kind == "WiggleApp" && !appendage::of(st, self.ticks_per_second()).simplified;
        if sprite.kind != "Sprite2D" && !plain_appendage {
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
        let Some(picture) = self.pictures.get(&sprite.image_id) else {
            return Err(ImportError::MissingPicture(sprite.name.clone()));
        };
        Ok(self.store(sprite.image_id, picture))
    }

    /// The sprite's normal map, when it has one the size of its picture; a map of another size
    /// or one that is not a PNG is left out with a warning.
    fn normal_map(
        &mut self,
        sprite: &Sprite<'_>,
        picture: Option<&StoredPicture>,
    ) -> Option<String> {
        let size = picture?.size;
        if sprite.normal_id == 0 {
            return None;
        }
        let map = self.pictures.get(&sprite.normal_id)?;
        let stored = self.store(sprite.normal_id, map);
        match stored {
            Some(s) if s.size == size => Some(s.path),
            _ => {
                self.warnings
                    .add(WarningCode::NormalMapIgnored, &sprite.name);
                None
            }
        }
    }

    /// Puts the picture with this id into the archive once and says where it is; `None` when it
    /// is not a PNG.
    fn store(&mut self, id: i64, picture: &Picture<'_>) -> Option<StoredPicture> {
        if let Some(known) = self.image_paths.get(&id) {
            return Some(known.clone());
        }
        if picture.animated {
            self.warnings
                .add(WarningCode::AnimationIgnored, picture.name);
        }
        let Some(size) = png::size(&picture.png) else {
            self.warnings.add(WarningCode::PictureNotPng, picture.name);
            return None;
        };
        // Older files repeat a copied sprite's picture; one stored copy serves them all.
        let same = self
            .images
            .iter()
            .find(|(_, bytes)| bytes.as_slice() == &*picture.png)
            .map(|(path, _)| path.clone());
        if let Some(path) = same {
            let stored = StoredPicture { path, size };
            self.image_paths.insert(id, stored.clone());
            return Some(stored);
        }
        let path = format!("images/remix-{}.png", self.images.len() + 1);
        self.images.insert(path.clone(), picture.png.to_vec());
        let stored = StoredPicture { path, size };
        self.image_paths.insert(id, stored.clone());
        Some(stored)
    }

    /// How fast Remix's clock runs: once a second when it counts time, else once a frame.
    fn ticks_per_second(&self) -> f64 {
        if self.delta_time {
            1.0
        } else {
            REMIX_FRAMES_PER_SECOND
        }
    }

    /// Remix sways a part by `sin(time * frequency) * amplitude` on each axis.
    fn wobble(&self, st: &Variant) -> Option<Wobble> {
        let num = |key: &str| st.get(key).and_then(Variant::as_f64).unwrap_or(0.0);
        let ticks_per_second = self.ticks_per_second();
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
