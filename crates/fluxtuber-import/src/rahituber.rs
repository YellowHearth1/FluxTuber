//! RahiTuber layer sets (`.xml` plus picture files) to FluxTuber.
//!
//! A clean-room importer written from the file's observable structure; no RahiTuber code is
//! used. The file is `<Config><layers><layer …>` with one `<layer>` per layer. Each layer has
//! `posX`/`posY` (pixels from the window centre), `rot` (degrees, clockwise), `scaleX`/`scaleY`,
//! `pivotX`/`pivotY` (fractions of the idle picture), and child elements such as `<IdleSprite
//! path=…>`, `<TalkSprite>`, `<BlinkSprite>` and `<TalkBlinkSprite>`. A non-idle picture may sit
//! `idleOffsetX`/`idleOffsetY` pixels away from the idle one. The first layer in the file is
//! drawn on top. Folders (`isFolder`) add their position, turn and size to the layers inside
//! them (`inFolder`). `motionParent` only links physics, not placement, so every layer becomes a
//! top-level FluxTuber part.
//!
//! Picture paths in the file point to the author's own computer, so pictures are matched by
//! file name only, ignoring letter case. States (hotkeys that show and hide layers) become
//! toggles and expressions; see [`states`].

use std::collections::{BTreeMap, HashMap};

use fluxtuber_format::{Blink, Bounce, BounceKind, Effects, Part, Visibility, Vowel};
use roxmltree::{Document, Node};

use crate::Imported;
use crate::error::{ImportError, WarningCode, Warnings};
use crate::png;
use crate::rig::{Draft, StoredPicture, finish, round2};

mod anim;
mod breath;
mod clip;
mod look;
mod motion;
mod paint;
mod states;
mod track;

/// RahiTuber's own defaults for attributes a file leaves out.
mod defaults {
    pub const BLINK_DELAY_S: f64 = 6.0;
    pub const BLINK_DURATION_S: f64 = 0.2;
    pub const BOUNCE_HEIGHT_PX: f64 = 80.0;
    pub const BOUNCE_TIME_S: f64 = 0.333;
    /// Screaming for a layer with a scream picture: FluxTuber's usual level, because RahiTuber
    /// counts its scream threshold against the streamer's own loudest level, and the usual
    /// shake when the layer does not say how it shakes (see `paint::scream`).
    pub const SCREAM: fluxtuber_format::Scream = fluxtuber_format::Scream {
        level: 0.75,
        shake_px: 4.0,
    };
}

/// What a RahiTuber bounce type becomes: 1 follows loudness, 2 jumps regularly, 3 jumps once.
/// Other types do not jump while talking.
fn bounce_kind(bounce_type: i64) -> Option<BounceKind> {
    match bounce_type {
        1 => Some(BounceKind::Loudness),
        2 => Some(BounceKind::Rhythm),
        3 => Some(BounceKind::Start),
        _ => None,
    }
}

/// RahiTuber's mouth shapes for sounds (with `usePhonemes` on) that FluxTuber has a vowel
/// mouth for: open becomes "a", wide "e", sibilance (teeth showing) "i", narrow "u".
const VOWEL_SPRITES: [(&str, Vowel); 4] = [
    ("OpenSprite", Vowel::A),
    ("WideSprite", Vowel::E),
    ("SibilanceSprite", Vowel::I),
    ("NarrowSprite", Vowel::U),
];

/// Mouth pictures FluxTuber does not use, listed so the user hears they were skipped. The
/// first four are used when the layer has `usePhonemes` on (see [`VOWEL_SPRITES`]).
/// `ScreamSprite` is used: it becomes a part shown while screaming.
const EXTRA_MOUTH_SPRITES: [&str; 10] = [
    "OpenSprite",
    "WideSprite",
    "SibilanceSprite",
    "PlosiveSprite",
    "NarrowSprite",
    "OpenScreamSprite",
    "WideScreamSprite",
    "SibilanceScreamSprite",
    "PlosiveScreamSprite",
    "NarrowScreamSprite",
];

/// True when the text looks like a RahiTuber layer set.
pub fn looks_like_rahituber(xml: &[u8]) -> bool {
    let head = &xml[..xml.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    text.contains("<Config") && (text.contains("<layers") || xml.len() > head.len())
}

/// The file name part of a path written on Windows or Unix, in lower case.
pub fn picture_key(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// One picture of a layer, how far it sits from the idle picture, and its sprite sheet.
#[derive(Clone)]
struct LayerPicture {
    stored: StoredPicture,
    offset: (f64, f64),
    sheet: Option<fluxtuber_format::Sheet>,
    /// The picture's tint and opacity.
    tint: (Option<String>, f32),
}

impl LayerPicture {
    /// The size of one frame: the whole picture unless it is a sprite sheet.
    fn frame(&self) -> (f64, f64) {
        let (w, h) = self.stored.size;
        match self.sheet {
            Some(s) => {
                let (fw, fh) = s.frame_size(w as f32, h as f32);
                (f64::from(fw), f64::from(fh))
            }
            None => (f64::from(w), f64::from(h)),
        }
    }
}

/// A layer's placement, after adding its folder's.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    rot: f64,
    sx: f64,
    sy: f64,
}

/// Converts a layer set. `pictures` maps [`picture_key`] names to file bytes.
pub fn import(
    xml: &[u8],
    pictures: &HashMap<String, Vec<u8>>,
    name: &str,
) -> Result<Imported, ImportError> {
    let text = std::str::from_utf8(xml).map_err(|_| bad("the file is not UTF-8 text"))?;
    let doc = Document::parse(text).map_err(|e| ImportError::BadRahiTuber(e.to_string()))?;
    let root = doc.root_element();
    if !root.has_tag_name("Config") {
        return Err(bad("the file has no <Config> element"));
    }
    let layers_node =
        child(root, "layers").ok_or_else(|| bad("the file has no <layers> element"))?;
    let layers: Vec<Node> = layers_node
        .children()
        .filter(|n| n.has_tag_name("layer"))
        .collect();

    let folders: HashMap<&str, Node> = layers
        .iter()
        .filter(|l| flag(**l, "isFolder", false))
        .filter_map(|l| l.attribute("id").map(|id| (id, *l)))
        .collect();

    let mut warnings = Warnings::default();
    let folder_of = |layer: &Node| layer.attribute("inFolder").and_then(|id| folders.get(id));
    let by_id: HashMap<&str, Node> = layers
        .iter()
        .filter_map(|l| l.attribute("id").map(|id| (id, *l)))
        .collect();
    let states = states::read(root, &layers);
    let views: Vec<states::Layer> = layers
        .iter()
        .filter(|l| !flag(**l, "isFolder", false))
        .map(|l| states::Layer::of(*l, folder_of(l).copied()).hiding_with(*l, &by_id))
        .collect();
    let changes = states.changes(&views, &mut warnings);
    // Layers hidden at first are kept when a state brings them in.
    let brought_in: std::collections::HashSet<&str> = changes
        .iter()
        .flat_map(|c| c.show.iter().map(String::as_str))
        .collect();
    let mut parts_of: HashMap<String, Vec<String>> = HashMap::new();
    let mut drafts: Vec<Draft> = Vec::new();
    let mut store = PictureStore {
        pictures,
        images: BTreeMap::new(),
        stored: HashMap::new(),
    };
    let mut effects = Effects {
        bounce_on_talk: None,
        brighten_on_talk: None,
        dim_when_silent: None,
        scream: None,
        blink: None,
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

    let count = layers.len();
    for (index, layer) in layers.iter().enumerate() {
        if flag(*layer, "isFolder", false) {
            continue;
        }
        let folder = folder_of(layer);
        let view = states::Layer::of(*layer, folder.copied()).hiding_with(*layer, &by_id);
        if !states.shows_at_first(&view) && !brought_in.contains(view.id) {
            continue;
        }
        let label = layer.attribute("name").unwrap_or("").to_owned();
        let place = placement(*layer, folder.copied());
        note_quirks(*layer, &label, place, &mut warnings);

        let idle = store.load(*layer, "IdleSprite", &mut warnings)?;
        let Some(idle_size) = idle.as_ref().map(LayerPicture::frame) else {
            continue;
        };
        let talk = store.load(*layer, "TalkSprite", &mut warnings)?;
        let blink = store.load(*layer, "BlinkSprite", &mut warnings)?;
        let talk_blink = store.load(*layer, "TalkBlinkSprite", &mut warnings)?;
        let scream = store.load(*layer, "ScreamSprite", &mut warnings)?;
        let mut sounds = Vec::new();
        if flag(*layer, "talking", false) && flag(*layer, "usePhonemes", false) {
            for (tag, vowel) in VOWEL_SPRITES {
                if let Some(picture) = store.load(*layer, tag, &mut warnings)? {
                    sounds.push((picture, vowel));
                }
            }
        }

        // With mouths for sounds the layer swaps while talking even without a talking picture.
        let swaps = flag(*layer, "talking", false) && (talk.is_some() || !sounds.is_empty());
        let blinks = flag(*layer, "useBlink", false) && blink.is_some();
        let talk_blinks = blinks && flag(*layer, "talkBlink", false) && talk_blink.is_some();
        let (mouth_idle, mouth_talk) = if swaps {
            (Visibility::Closed, Visibility::Open)
        } else {
            (Visibility::Any, Visibility::Any)
        };
        let eyes_open = if blinks {
            Visibility::Open
        } else {
            Visibility::Any
        };

        // (picture, mouth, eyes, scream, vowel, name suffix)
        let any = Visibility::Any;
        let mut variants = vec![(idle, mouth_idle, eyes_open, any, None, String::new())];
        let talk_eyes = if talk_blinks {
            Visibility::Open
        } else {
            Visibility::Any
        };
        if swaps {
            variants.push((talk, mouth_talk, talk_eyes, any, None, " (talk)".into()));
        }
        // Mouths for sounds stand in for the talking picture while the vowel is heard.
        for (picture, vowel) in sounds {
            let suffix = format!(" ({})", vowel.letter());
            let mouth = (
                Some(picture),
                mouth_talk,
                talk_eyes,
                any,
                Some(vowel),
                suffix,
            );
            variants.push(mouth);
        }
        if blinks {
            let suffix = " (blink)".into();
            variants.push((blink, mouth_idle, Visibility::Closed, any, None, suffix));
        }
        if talk_blinks {
            let suffix = " (talk blink)".into();
            variants.push((
                talk_blink,
                mouth_talk,
                Visibility::Closed,
                any,
                None,
                suffix,
            ));
        }
        // The scream picture stands in for the talking one while screaming; the talking
        // picture hides then because the avatar has a scream part (docs/FORMAT.md).
        if swaps && scream.is_some() {
            let suffix = " (scream)".into();
            variants.push((scream, mouth_talk, any, Visibility::Open, None, suffix));
            effects.scream.get_or_insert(paint::scream(*layer));
        }

        // The first layer is drawn on top; every picture of one layer shares its draw order.
        let z = i32::try_from(count - index).unwrap_or(i32::MAX);
        let pivot = (number(*layer, "pivotX", 0.5), number(*layer, "pivotY", 0.5));
        let (breathe, sway) = breath::of(*layer);
        let mut drag = motion::of(*layer);
        if let Some(d) = drag.as_mut() {
            d.stretch = motion::stretch(*layer, idle_size);
        }
        let (blend, blend_ignored) = paint::blend(*layer);
        if blend_ignored {
            warnings.add(WarningCode::BlendModeIgnored, &label);
        }
        let spin = paint::spin(*layer);
        let track::Follow {
            look,
            other_input,
            rest_grow,
        } = track::of(root, *layer);
        if other_input {
            warnings.add(WarningCode::FollowInputIgnored, &label);
        }
        let first_part = drafts.len();
        for (picture, mouth, eyes, scream, vowel, suffix) in variants {
            let Some(picture) = picture else {
                continue;
            };
            let (w, h) = picture.frame();
            let (offset, sheet) = (picture.offset, picture.sheet);
            let (tint, opacity) = picture.tint.clone();
            let path = picture.stored.path;
            // The pivot is a point on the idle picture; other pictures are centred on the idle
            // picture's centre moved by their idle offset. A sprite sheet counts one frame.
            let pivot_x = w / 2.0 + offset.0 + (pivot.0 - 0.5) * idle_size.0;
            let pivot_y = h / 2.0 + offset.1 + (pivot.1 - 0.5) * idle_size.1;
            let part = Part {
                id: format!("p{}", drafts.len() + 1),
                name: format!("{label}{suffix}").chars().take(100).collect(),
                parent: None,
                image: Some(path),
                x: round2(place.x) as f32,
                y: round2(place.y) as f32,
                pivot_x: round2(pivot_x) as f32,
                pivot_y: round2(pivot_y) as f32,
                rotation_deg: round2(place.rot) as f32,
                scale: round2(
                    ((place.sx.abs() + place.sy.abs()) / 2.0 * (1.0 + f64::from(rest_grow)))
                        .max(0.01),
                ) as f32,
                z,
                mouth,
                eyes,
                wobble: sway,
                hop: None,
                spin,
                rock: None,
                breathe,
                drag,
                flip_x: false,
                flip_y: false,
                opacity,
                blend,
                clip: false,
                ignore_bounce: false,
                tint,
                rainbow_ms: None,
                sheet,
                vowel,
                hit: None,
                bend: None,
                look,
                mic: Visibility::Any,
                sound: Visibility::Any,
                scream,
                twist: None,
                normal_map: None,
                clip_invert: false,
                clip_to: Vec::new(),
            };
            drafts.push(Draft {
                part,
                size: Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32)),
            });
        }
        if !view.id.is_empty() {
            let made = drafts[first_part..].iter().map(|d| d.part.id.clone());
            parts_of.entry(view.id.to_owned()).or_default().extend(made);
        }
        take_effects(*layer, &mut effects);
    }
    if effects.bounce_on_talk.is_some() {
        stay_still(&layers, &parts_of, &mut drafts);
    }
    for name in clip::apply(&layers, &parts_of, &mut drafts) {
        warnings.add(WarningCode::ClipSimplified, &name);
    }
    let mut archive = finish(name, drafts, store.images, effects)?;
    let (expressions, toggles) = states::to_moods(&changes, &parts_of, &mut warnings);
    archive.manifest.expressions = expressions;
    archive.manifest.toggles = toggles;
    Ok(Imported {
        archive,
        warnings: warnings.into_vec(),
    })
}

/// Puts each picture file into the archive once, however many layers use it.
struct PictureStore<'p> {
    pictures: &'p HashMap<String, Vec<u8>>,
    images: BTreeMap<String, Vec<u8>>,
    stored: HashMap<String, StoredPicture>,
}

impl PictureStore<'_> {
    /// The picture named by the layer's `element` child, or `None` when the layer has none.
    fn load(
        &mut self,
        layer: Node,
        element: &str,
        warnings: &mut Warnings,
    ) -> Result<Option<LayerPicture>, ImportError> {
        let Some(node) = child(layer, element) else {
            return Ok(None);
        };
        let Some(path) = node.attribute("path").filter(|p| !p.is_empty()) else {
            return Ok(None);
        };
        let offset = (
            number(node, "idleOffsetX", 0.0),
            number(node, "idleOffsetY", 0.0),
        );
        let (sheet, simplified) = anim::of(layer, element);
        let tint = look::tint(layer, element);
        if simplified {
            warnings.add(WarningCode::AnimationIgnored, &picture_key(path));
        }
        let key = picture_key(path);
        if let Some(stored) = self.stored.get(&key) {
            return Ok(Some(LayerPicture {
                stored: stored.clone(),
                offset,
                sheet,
                tint,
            }));
        }
        let bytes = self
            .pictures
            .get(&key)
            .ok_or_else(|| ImportError::MissingPicture(key.clone()))?;
        let Some(size) = png::size(bytes) else {
            warnings.add(WarningCode::PictureNotPng, &key);
            return Ok(None);
        };
        let path = format!("images/rahi-{}.png", self.stored.len() + 1);
        self.images.insert(path.clone(), bytes.clone());
        let stored = StoredPicture { path, size };
        self.stored.insert(key, stored.clone());
        Ok(Some(LayerPicture {
            stored,
            offset,
            sheet,
            tint,
        }))
    }
}

fn bad(reason: &str) -> ImportError {
    ImportError::BadRahiTuber(reason.to_owned())
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|n| n.has_tag_name(tag))
}

fn number(node: Node, attribute: &str, default: f64) -> f64 {
    node.attribute(attribute)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn flag(node: Node, attribute: &str, default: bool) -> bool {
    match node.attribute(attribute).map(str::trim) {
        Some("true" | "1") => true,
        Some("false" | "0") => false,
        _ => default,
    }
}

fn placement(layer: Node, folder: Option<Node>) -> Place {
    let own = Place {
        x: number(layer, "posX", 0.0),
        y: number(layer, "posY", 0.0),
        rot: number(layer, "rot", 0.0),
        sx: number(layer, "scaleX", 1.0),
        sy: number(layer, "scaleY", 1.0),
    };
    let Some(f) = folder else { return own };
    Place {
        x: own.x + number(f, "posX", 0.0),
        y: own.y + number(f, "posY", 0.0),
        rot: own.rot + number(f, "rot", 0.0),
        sx: own.sx * number(f, "scaleX", 1.0),
        sy: own.sy * number(f, "scaleY", 1.0),
    }
}

fn note_quirks(layer: Node, label: &str, place: Place, warnings: &mut Warnings) {
    // A late or soft follower trails behind (see `motion`); copying the other layer's own
    // turning and size is still left out.
    if motion::linked(layer) {
        warnings.add(WarningCode::MotionLinksIgnored, label);
    }
    if place.sx < 0.0 || place.sy < 0.0 {
        warnings.add(WarningCode::MirroredChildrenIgnored, label);
    }
    if (place.sx.abs() - place.sy.abs()).abs() > 0.01 {
        warnings.add(WarningCode::StretchAveraged, label);
    }
    let used = flag(layer, "usePhonemes", false) && flag(layer, "talking", false);
    let extra_mouth = EXTRA_MOUTH_SPRITES.iter().any(|tag| {
        if used && VOWEL_SPRITES.iter().any(|(t, _)| t == tag) {
            return false;
        }
        child(layer, tag)
            .and_then(|n| n.attribute("path"))
            .is_some_and(|p| !p.is_empty())
    });
    if extra_mouth {
        warnings.add(WarningCode::ExtraMouthShapesIgnored, label);
    }
}

/// The first layer that bounces or blinks sets the avatar's jump and blink timing.
/// RahiTuber bounces each layer by its own settings, so a layer that does not bounce
/// (`bounceType` 0) stays where it is while the others jump, unless it moves with another layer.
/// FluxTuber jumps the whole avatar, so such a layer's parts stay with `ignore_bounce`.
fn stay_still(layers: &[Node], parts_of: &HashMap<String, Vec<String>>, drafts: &mut [Draft]) {
    for layer in layers {
        let bounces = bounce_kind(number(*layer, "bounceType", 0.0) as i64).is_some();
        if bounces || flag(*layer, "isFolder", false) || motion::linked(*layer) {
            continue;
        }
        let Some(own) = layer.attribute("id").and_then(|id| parts_of.get(id)) else {
            continue;
        };
        for draft in drafts.iter_mut().filter(|d| own.contains(&d.part.id)) {
            draft.part.ignore_bounce = true;
        }
    }
}

fn take_effects(layer: Node, effects: &mut Effects) {
    let bounce_type = number(layer, "bounceType", 0.0) as i64;
    if let (None, Some(kind)) = (effects.bounce_on_talk, bounce_kind(bounce_type)) {
        let height = number(layer, "bounceHeight", defaults::BOUNCE_HEIGHT_PX)
            .abs()
            .min(1000.0);
        let seconds = number(layer, "bounceTime", defaults::BOUNCE_TIME_S).clamp(0.05, 10.0);
        effects.bounce_on_talk = Some(Bounce {
            height_px: round2(height) as f32,
            duration_ms: (seconds * 1000.0) as u32,
            kind,
            // RahiTuber also moves a bouncing layer sideways, turns it and grows it by the same
            // share of the bounce (`bounceMoveX`, `bounceRotation`, `bounceScaleX/Y`).
            shift_px: round2(number(layer, "bounceMoveX", 0.0).clamp(-1000.0, 1000.0)) as f32,
            turn_deg: round2(number(layer, "bounceRotation", 0.0).clamp(-90.0, 90.0)) as f32,
            grow: round2(
                ((number(layer, "bounceScaleX", 0.0) + number(layer, "bounceScaleY", 0.0)) / 2.0)
                    .clamp(-0.9, 2.0),
            ) as f32,
        });
    }
    if effects.blink.is_none() && flag(layer, "useBlink", false) {
        let every =
            (number(layer, "blinkTime", defaults::BLINK_DELAY_S) * 1000.0).clamp(500.0, 60_000.0);
        let lasts = (number(layer, "blinkDur", defaults::BLINK_DURATION_S) * 1000.0)
            .clamp(20.0, every - 1.0);
        effects.blink = Some(Blink {
            interval_ms: every as u32,
            duration_ms: lasts as u32,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_that_does_not_bounce_stays_while_the_others_jump() {
        let doc = Document::parse(
            r#"<layers><layer id="body" bounceType="3"/><layer id="desk"/>
               <layer id="hair" motionParent="body"/><layer id="box" isFolder="1"/></layers>"#,
        )
        .expect("test xml");
        let layers: Vec<Node> = doc
            .root_element()
            .children()
            .filter(|n| n.is_element())
            .collect();
        let parts_of: HashMap<String, Vec<String>> = ["body", "desk", "hair"]
            .iter()
            .enumerate()
            .map(|(i, l)| ((*l).to_owned(), vec![format!("p{}", i + 1)]))
            .collect();
        let mut drafts: Vec<Draft> = (1..=3)
            .map(|i| Draft {
                part: serde_json::from_str(&format!(r#"{{"id": "p{i}", "x": 0, "y": 0}}"#))
                    .expect("a part"),
                size: None,
            })
            .collect();
        stay_still(&layers, &parts_of, &mut drafts);
        let stays: Vec<bool> = drafts.iter().map(|d| d.part.ignore_bounce).collect();
        assert_eq!(
            stays,
            [false, true, false],
            "the desk stays, the hair moves with the body"
        );
    }

    #[test]
    fn a_bounce_also_moves_turns_and_grows_the_avatar() {
        let xml = r#"<layer bounceType="2" bounceHeight="60" bounceTime="0.5"
            bounceMoveX="-12" bounceRotation="7.5" bounceScaleX="0.1" bounceScaleY="0.3"/>"#;
        let doc = Document::parse(xml).expect("xml");
        let mut effects = Effects {
            bounce_on_talk: None,
            ..Effects::default()
        };
        take_effects(doc.root_element(), &mut effects);
        let b = effects.bounce_on_talk.expect("a bounce");
        assert_eq!((b.height_px, b.duration_ms), (60.0, 500));
        assert_eq!((b.shift_px, b.turn_deg, b.grow), (-12.0, 7.5, 0.2));
        assert_eq!(b.kind, BounceKind::Rhythm);
    }
}
