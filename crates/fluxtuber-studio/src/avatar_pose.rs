//! Where every picture of an avatar sits, the same way the overlay places them, so the window
//! can draw the avatar on a canvas. A pose to place points or parts on stands still; the live
//! preview passes a [`Clock`] to add swaying and hops as the overlay draws them.

use std::collections::HashMap;

use fluxtuber_format::expression::Shown;
use fluxtuber_format::manifest::{Bend, Twist};
use fluxtuber_format::{AvatarBody, Breathe, Hop, Manifest, Part, Visibility, Vowel};

/// One picture of the avatar as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The part's id; empty for a frames avatar's single picture.
    pub id: String,
    /// Picture path in the avatar file.
    pub image: String,
    /// Where the part's pivot sits on the canvas, in canvas pixels.
    pub x: f32,
    pub y: f32,
    /// Clockwise rotation in degrees and uniform scale, both about the pivot.
    pub angle_deg: f32,
    pub scale: f32,
    /// The pivot inside the picture, in picture pixels.
    pub pivot_x: f32,
    pub pivot_y: f32,
    /// Mirrored around the picture's own centre.
    pub flip_x: bool,
    pub flip_y: bool,
    /// The picture's own squash while it hops, across and down: 1 at rest. Children keep
    /// their shape.
    pub stretch: (f32, f32),
    /// How see-through the picture is, 0 to 1. Blend modes are drawn normally here; the
    /// overlay draws them.
    pub opacity: f32,
    /// The part, or one it hangs from, stays put while the whole avatar jumps.
    pub ignores_bounce: bool,
    /// The colour the picture is multiplied by, if any.
    pub tint: Option<[u8; 3]>,
    /// Drawn only where this part's picture is (`clip`): the parent's id, when the parent has
    /// a picture that is not a sprite sheet.
    pub clip_parent: Option<String>,
    /// Bends along its length (`bend`), when its picture is not a sprite sheet of several
    /// frames, as the overlay bends it; and in the live preview, which step of its wag it is at.
    pub bend: Option<Bend>,
    pub wag_step: u8,
    /// In the live preview, a part that leans from side to side (`twist`), when it does not
    /// bend and its picture is not a sprite sheet of several frames, and how far through its
    /// swing it is, in the preview's steps. `None` standing still.
    pub twist: Option<(Twist, u8)>,
    /// The normal map's picture path (`normal_map`), for the light.
    pub normal_map: Option<String>,
}

/// A moment of the live preview: how far into the sway clock, and how long ago speech started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub seconds: f32,
    /// `None` while silent.
    pub since_talk_ms: Option<f32>,
}

/// How far through its arc a hop is at `ms` after speech started: 0, up to 1, and back to 0.
pub fn hop_at(hop: Hop, ms: Option<f32>) -> f32 {
    let Some(ms) = ms else {
        return 0.0;
    };
    let t = ms / hop.duration_ms.max(1) as f32;
    if (0.0..1.0).contains(&t) {
        (std::f32::consts::PI * t).sin()
    } else {
        0.0
    }
}

/// The size factor of a breathing part `seconds` into the clock, as the overlay draws it.
pub fn breath_at(b: Breathe, seconds: f32) -> f32 {
    let period = b.period_ms.max(1) as f32 / 1000.0;
    1.0 + b.amount * (2.0 * std::f32::consts::PI * seconds / period).sin()
}

/// The picture's squash for a part's hop at this moment, as the overlay draws it.
fn stretch(part: &Part, clock: Option<Clock>) -> (f32, f32) {
    let (Some(hop), Some(c)) = (part.hop, clock) else {
        return (1.0, 1.0);
    };
    let s = hop.squash * hop_at(hop, c.since_talk_ms);
    (1.0 + s / 2.0, 1.0 - s)
}

/// What the avatar is doing: decides which parts show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub talking: bool,
    pub eyes_closed: bool,
    pub mic_off: bool,
    pub sound_off: bool,
    /// Talking very loudly (docs/FORMAT.md, `scream`).
    pub screaming: bool,
    /// The vowel heard; after [`Look::for_parts`], the vowel whose mouth shows (FORMAT.md,
    /// `vowel`), or none for the plain talking mouth.
    pub vowel: Option<Vowel>,
}

impl Look {
    /// Silent, eyes open, microphone and sound on.
    pub const REST: Look = Look {
        talking: false,
        eyes_closed: false,
        mic_off: false,
        sound_off: false,
        screaming: false,
        vowel: None,
    };

    /// Whether a part with these settings shows now (its parents are checked apart).
    pub fn shows(self, part: &Part) -> bool {
        fn fits(v: Visibility, open: bool) -> bool {
            match v {
                Visibility::Any => true,
                Visibility::Open => open,
                Visibility::Closed => !open,
            }
        }
        // While screaming, the scream mouth takes the place of every talking mouth, and a vowel
        // mouth takes the place of the plain one (the overlay's mouths.js does the same).
        let plain_mouth = part.mouth == Visibility::Open
            && part.scream == Visibility::Any
            && part.vowel.is_none();
        let mouth_fits = match part.vowel {
            Some(v) => self.vowel == Some(v) && !self.screaming,
            None => !((self.screaming || self.vowel.is_some()) && plain_mouth),
        };
        fits(part.mouth, self.talking)
            && fits(part.eyes, !self.eyes_closed)
            && fits(part.mic, !self.mic_off)
            && fits(part.sound, !self.sound_off)
            && fits(part.scream, self.screaming)
            && mouth_fits
    }

    /// The look as the overlay draws it for this avatar: screaming needs talking and a part
    /// that is shown only while screaming; otherwise the talking mouth stays.
    pub fn for_parts(self, parts: &[Part]) -> Look {
        let can_scream = parts.iter().any(|p| p.scream == Visibility::Open);
        Look {
            screaming: self.screaming && self.talking && can_scream,
            vowel: shown_vowel(parts, self.talking, self.vowel),
            ..self
        }
    }
}

/// Which vowel mouth shows: the heard vowel if the avatar has a mouth for it; with no vowel
/// heard or none drawn for it, the plain talking mouth (`None`), or the `a` mouth (else the
/// first) of an avatar drawn only with vowel mouths. As the overlay's mouths.js.
fn shown_vowel(parts: &[Part], talking: bool, heard: Option<Vowel>) -> Option<Vowel> {
    if !talking {
        return None;
    }
    let drawn: Vec<Vowel> = parts.iter().filter_map(|p| p.vowel).collect();
    if heard.is_some_and(|v| drawn.contains(&v)) {
        return heard;
    }
    let plain = parts
        .iter()
        .any(|p| p.vowel.is_none() && p.mouth == Visibility::Open && p.scream == Visibility::Any);
    if plain || drawn.is_empty() {
        return None;
    }
    Some(if drawn.contains(&Vowel::A) {
        Vowel::A
    } else {
        drawn[0]
    })
}

/// Where a part's origin sits on the canvas and how it is turned and sized there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct World {
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
    pub scale: f32,
}

impl World {
    pub const ORIGIN: World = World {
        x: 0.0,
        y: 0.0,
        angle_deg: 0.0,
        scale: 1.0,
    };

    /// A point given in this frame (turned and sized like it), on the canvas.
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.angle_deg.to_radians().sin_cos();
        (
            self.x + self.scale * (x * cos - y * sin),
            self.y + self.scale * (x * sin + y * cos),
        )
    }

    /// A canvas point in this frame: the opposite of [`World::apply`].
    pub fn unapply(self, x: f32, y: f32) -> (f32, f32) {
        let (sin, cos) = self.angle_deg.to_radians().sin_cos();
        let (dx, dy) = ((x - self.x) / self.scale, (y - self.y) / self.scale);
        (dx * cos + dy * sin, -dx * sin + dy * cos)
    }

    /// The frame of a child part placed in this one at this moment of the preview, if any.
    fn child(self, part: &Part, clock: Option<Clock>) -> World {
        let (mut lx, mut ly) = (part.x, part.y);
        if let Some(c) = clock {
            if let Some(w) = part.wobble {
                let turn = 2.0 * std::f32::consts::PI * c.seconds;
                lx += w.x_amp * (turn * w.x_freq).sin();
                ly += w.y_amp * (turn * w.y_freq).sin();
            }
            if let Some(h) = part.hop {
                ly -= h.height_px * hop_at(h, c.since_talk_ms);
            }
        }
        let (x, y) = self.apply(lx, ly);
        let (mut turn, mut size) = (part.rotation_deg, part.scale);
        if let Some(c) = clock {
            if let Some(s) = part.spin {
                turn += (s.deg_per_s * c.seconds) % 360.0;
            }
            if let Some(r) = part.rock {
                turn += r.deg_at(f64::from(c.seconds));
            }
            if let Some(b) = part.breathe {
                size *= breath_at(b, c.seconds);
            }
        }
        World {
            x,
            y,
            angle_deg: self.angle_deg + turn,
            scale: self.scale * size,
        }
    }
}

/// The pictures shown at rest, bottom first.
pub fn rest(manifest: &Manifest) -> Vec<Placed> {
    match &manifest.avatar {
        AvatarBody::Frames(frames) => vec![Placed {
            id: String::new(),
            image: frames.idle.clone(),
            x: 0.0,
            y: 0.0,
            angle_deg: 0.0,
            scale: 1.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
            flip_x: false,
            flip_y: false,
            opacity: 1.0,
            stretch: (1.0, 1.0),
            ignores_bounce: false,
            tint: None,
            clip_parent: None,
            bend: None,
            wag_step: 0,
            twist: None,
            normal_map: None,
        }],
        AvatarBody::Rig(rig) => pose(&rig.parts, Look::REST),
    }
}

/// The pictures of a rig shown with this look, bottom first, standing still.
pub fn pose(parts: &[Part], look: Look) -> Vec<Placed> {
    pose_at(parts, look, None)
}

/// The same at a moment of the overlay's clock: swaying and hopping parts are where the
/// overlay would draw them then. `None` stands still.
pub fn pose_at(parts: &[Part], look: Look, clock: Option<Clock>) -> Vec<Placed> {
    pose_shown(parts, look, clock, &Shown::default())
}

/// The same with an expression and toggles on: `shown` hides parts (with their children),
/// swaps pictures and moves parts, as the overlay does.
pub fn pose_shown(parts: &[Part], look: Look, clock: Option<Clock>, shown: &Shown) -> Vec<Placed> {
    if !shown.moves.is_empty() {
        // The mood's moves, added to each part's own place; children follow as usual.
        let moved: Vec<Part> = parts
            .iter()
            .map(|p| {
                let mut p = p.clone();
                if let Some(n) = shown.moves.get(&p.id) {
                    p.x += n.dx;
                    p.y += n.dy;
                    p.rotation_deg += n.turn_deg;
                }
                p
            })
            .collect();
        let still = Shown {
            moves: Default::default(),
            ..shown.clone()
        };
        return pose_shown(&moved, look, clock, &still);
    }
    let by_id = index(parts);
    let look = look.for_parts(parts);
    let mut drawn: Vec<&Part> = parts.iter().filter(|p| p.image.is_some()).collect();
    // A stable sort keeps file order among parts with the same z, as the overlay does.
    drawn.sort_by_key(|p| p.z);
    drawn
        .into_iter()
        .filter(|part| {
            chain(part, &by_id)
                .iter()
                .all(|p| look.shows(p) && !shown.hidden.contains(&p.id))
        })
        .filter_map(|part| {
            let w = world_at(part, &by_id, clock);
            let image = shown.swaps.get(&part.id).or(part.image.as_ref())?;
            Some(Placed {
                id: part.id.clone(),
                image: image.clone(),
                x: w.x,
                y: w.y,
                angle_deg: w.angle_deg,
                scale: w.scale,
                pivot_x: part.pivot_x,
                pivot_y: part.pivot_y,
                flip_x: part.flip_x,
                flip_y: part.flip_y,
                stretch: stretch(part, clock),
                opacity: part.opacity.clamp(0.0, 1.0),
                ignores_bounce: chain(part, &by_id).iter().any(|p| p.ignore_bounce),
                tint: tint_at(part, clock),
                clip_parent: clip_parent(part, &by_id),
                bend: bend_of(part),
                wag_step: wag_step(part, clock),
                twist: twist_at(part, clock),
                normal_map: part.normal_map.clone(),
            })
        })
        .collect()
}

/// The parent a part is clipped to, as the overlay clips it: one with a picture that is not a
/// sprite sheet of several frames.
fn clip_parent(part: &Part, by_id: &HashMap<&str, &Part>) -> Option<String> {
    let parent = by_id.get(part.parent.as_deref()?)?;
    let sheet_of_many = parent.sheet.is_some_and(|s| s.columns * s.rows > 1);
    (part.clip && parent.image.is_some() && !sheet_of_many).then(|| parent.id.clone())
}

/// The bend the window draws: as the overlay, none for a sprite sheet of several frames.
fn bend_of(part: &Part) -> Option<Bend> {
    let sheet_of_many = part.sheet.is_some_and(|s| s.columns * s.rows > 1);
    part.bend.clone().filter(|b| b.is_valid() && !sheet_of_many)
}

/// Which of the preview's steps of a wag a wagging part is at; 0 standing still.
fn wag_step(part: &Part, clock: Option<Clock>) -> u8 {
    let (Some(wag), Some(c)) = (part.bend.as_ref().and_then(|b| b.wag), clock) else {
        return 0;
    };
    let swings = f64::from(c.seconds) * 1000.0 / f64::from(wag.period_ms.max(100));
    let steps = f64::from(crate::app::bend::WAG_STEPS);
    ((swings.fract() * steps).floor() as u8).min(crate::app::bend::WAG_STEPS - 1)
}

/// A leaning part's twist and its step of the swing at this moment, as the overlay leans it:
/// none for a part that bends or shows a sprite sheet of several frames.
fn twist_at(part: &Part, clock: Option<Clock>) -> Option<(Twist, u8)> {
    let (Some(twist), Some(c)) = (part.twist.filter(Twist::is_valid), clock) else {
        return None;
    };
    let sheet_of_many = part.sheet.is_some_and(|s| s.columns * s.rows > 1);
    if part.bend.is_some() || sheet_of_many {
        return None;
    }
    let swings = f64::from(c.seconds) * 1000.0 / f64::from(twist.period_ms.max(1));
    let steps = f64::from(crate::app::twist::TWIST_STEPS);
    let step = ((swings.fract() * steps).floor() as u8).min(crate::app::twist::TWIST_STEPS - 1);
    Some((twist, step))
}

/// Steps of the rainbow the preview shows in one round: each step is one more coloured copy of
/// the picture, so the round is cut into a few.
const RAINBOW_STEPS: f64 = 24.0;

/// The colour a part's picture is multiplied by at this moment: its tint, or in the live
/// preview the colour of its rainbow.
fn tint_at(part: &Part, clock: Option<Clock>) -> Option<[u8; 3]> {
    if let (Some(period), Some(c)) = (part.rainbow_ms, clock) {
        let period_f = f64::from(period.max(1));
        let step = (f64::from(c.seconds) * 1000.0 / period_f * RAINBOW_STEPS).floor();
        let ms = step / RAINBOW_STEPS * period_f;
        return Some(fluxtuber_format::manifest::rainbow_at(period, ms));
    }
    part.tint
        .as_deref()
        .and_then(fluxtuber_format::manifest::parse_tint)
}

/// Parts by id.
pub fn index(parts: &[Part]) -> HashMap<&str, &Part> {
    parts.iter().map(|p| (p.id.as_str(), p)).collect()
}

/// The chain from the root down to the part. A broken or looping chain (validated files have
/// none) stops where it breaks.
pub fn chain<'a>(part: &'a Part, by_id: &HashMap<&str, &'a Part>) -> Vec<&'a Part> {
    let mut chain = vec![part];
    let mut current = part;
    while let Some(parent) = current.parent.as_deref().and_then(|id| by_id.get(id)) {
        if chain.len() > by_id.len() {
            break;
        }
        chain.push(parent);
        current = parent;
    }
    chain.reverse();
    chain
}

/// The frame of the part's own origin on the canvas.
pub fn world(part: &Part, by_id: &HashMap<&str, &Part>) -> World {
    world_at(part, by_id, None)
}

/// The same at a moment of the live preview's clock, with every sway, hop and turn on the way.
pub fn world_at(part: &Part, by_id: &HashMap<&str, &Part>, clock: Option<Clock>) -> World {
    chain(part, by_id)
        .into_iter()
        .fold(World::ORIGIN, |w, p| w.child(p, clock))
}

/// The frame the part's own x, y, rotation and size are given in: its parent's, or the canvas.
pub fn parent_world(part: &Part, by_id: &HashMap<&str, &Part>) -> World {
    part.parent
        .as_deref()
        .and_then(|id| by_id.get(id))
        .map_or(World::ORIGIN, |parent| world(parent, by_id))
}

#[cfg(test)]
mod tests;
