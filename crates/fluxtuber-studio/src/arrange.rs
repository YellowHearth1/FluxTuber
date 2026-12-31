//! Placing an avatar's parts by hand (docs/editor/ASSEMBLY-EDITOR.md, stage A1): moving,
//! turning and sizing a part, moving the point it turns about, and changing which part lies on
//! top. Every change is given in canvas pixels and turned into the part's own numbers, which
//! are relative to its parent, so a part inside a group lands where the mouse is.

use fluxtuber_format::{Blink, Bounce, BounceKind, Part, Scream};

use crate::avatar_pose::{self, World};

pub mod checks;

/// Smallest and largest size a part can be given, as a multiple of its picture.
pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 20.0;

/// The part with this id.
fn find<'a>(parts: &'a [Part], id: &str) -> Option<&'a Part> {
    parts.iter().find(|p| p.id == id)
}

fn find_mut<'a>(parts: &'a mut [Part], id: &str) -> Option<&'a mut Part> {
    parts.iter_mut().find(|p| p.id == id)
}

/// The frame of the part's origin, and the frame its own numbers are given in.
pub fn frames(parts: &[Part], id: &str) -> Option<(World, World)> {
    let by_id = avatar_pose::index(parts);
    let part = find(parts, id)?;
    Some((
        avatar_pose::world(part, &by_id),
        avatar_pose::parent_world(part, &by_id),
    ))
}

/// Puts the part's origin (its pivot) at this canvas point. Its children move with it.
pub fn move_to(parts: &mut [Part], id: &str, x: f32, y: f32) {
    let Some((_, parent)) = frames(parts, id) else {
        return;
    };
    let (lx, ly) = parent.unapply(x, y);
    if let Some(part) = find_mut(parts, id) {
        part.x = lx;
        part.y = ly;
    }
}

/// Turns the part to this angle on the canvas, in degrees, about its pivot.
pub fn turn_to(parts: &mut [Part], id: &str, angle_deg: f32) {
    let Some((_, parent)) = frames(parts, id) else {
        return;
    };
    if let Some(part) = find_mut(parts, id) {
        part.rotation_deg = normal_angle(angle_deg - parent.angle_deg);
    }
}

/// Sizes the part to this multiple of its picture (its own number, not counting parents).
pub fn size_to(parts: &mut [Part], id: &str, scale: f32) {
    if let Some(part) = find_mut(parts, id) {
        part.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    }
}

/// An angle between -180 and 180 degrees.
pub fn normal_angle(deg: f32) -> f32 {
    let a = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if a.abs() < 1e-4 { 0.0 } else { a }
}

/// Moves the point the part turns about to this place in its picture, in picture pixels,
/// without moving anything on the canvas: the part and its children stay where they are.
pub fn set_pivot(parts: &mut [Part], id: &str, px: f32, py: f32) {
    let Some((world, _)) = frames(parts, id) else {
        return;
    };
    let Some(part) = find(parts, id) else {
        return;
    };
    let (old_x, old_y) = (part.pivot_x, part.pivot_y);
    // Where the new pivot is on the canvas now; the origin goes there.
    let (nx, ny) = world.apply(px - old_x, py - old_y);
    move_to(parts, id, nx, ny);
    let shift = (px - old_x, py - old_y);
    if let Some(part) = find_mut(parts, id) {
        part.pivot_x = px;
        part.pivot_y = py;
    }
    // Children hang off the origin: shifting it would shift them, so they shift back.
    for child in parts.iter_mut().filter(|p| p.parent.as_deref() == Some(id)) {
        child.x -= shift.0;
        child.y -= shift.1;
    }
}

/// Lays the part one step higher (`up`) or lower among all parts. Parts are numbered again
/// from 0 in the order they show, so equal numbers cannot hide the change.
pub fn restack(parts: &mut [Part], id: &str, up: bool) {
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|&i| parts[i].z);
    let Some(at) = order.iter().position(|&i| parts[i].id == id) else {
        return;
    };
    let other = if up { at + 1 } else { at.wrapping_sub(1) };
    if other < order.len() {
        order.swap(at, other);
    }
    for (z, i) in order.into_iter().enumerate() {
        parts[i].z = i32::try_from(z).unwrap_or(i32::MAX);
    }
}

/// Puts the part `id` where the part `place` lies among the layers; the parts between them
/// close up. Used when a layer is dragged onto another one in the list.
pub fn move_to_place(parts: &mut [Part], id: &str, place: &str) {
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|&i| parts[i].z);
    let (Some(from), Some(to)) = (
        order.iter().position(|&i| parts[i].id == id),
        order.iter().position(|&i| parts[i].id == place),
    ) else {
        return;
    };
    let moved = order.remove(from);
    order.insert(to, moved);
    for (z, i) in order.into_iter().enumerate() {
        parts[i].z = i32::try_from(z).unwrap_or(i32::MAX);
    }
}

/// The parts from the top one down, as a layer list shows them.
pub fn top_down(parts: &[Part]) -> Vec<&Part> {
    let mut list: Vec<&Part> = parts.iter().collect();
    list.sort_by_key(|p| p.z);
    list.reverse();
    list
}

/// How deep a part sits in groups: 0 for a part with no parent.
pub fn depth(parts: &[Part], part: &Part) -> usize {
    let by_id = avatar_pose::index(parts);
    avatar_pose::chain(part, &by_id).len().saturating_sub(1)
}

/// A made-up stretch of speech for the live preview: short bursts with pauses, like syllables
/// and breaths, repeating every few seconds. Each digit lasts [`SPEECH_STEP_MS`].
const SPEECH: &[u8] = b"1101101110001011011110000110111011000000";
const SPEECH_STEP_MS: u32 = 150;

fn speech_step(step: u32) -> bool {
    SPEECH[step as usize % SPEECH.len()] == b'1'
}

/// The vowel the live preview's made-up speech makes at this moment: a new one every 200 ms,
/// round all five, so every mouth drawn for a vowel shows now and then.
pub fn vowel_at(ms: u32) -> fluxtuber_format::Vowel {
    fluxtuber_format::Vowel::ALL[(ms / 200) as usize % fluxtuber_format::Vowel::ALL.len()]
}

/// When the burst of speech going on at this moment began.
pub fn talk_started(ms: u32) -> Option<u32> {
    let mut step = ms / SPEECH_STEP_MS;
    if !speech_step(step) {
        return None;
    }
    let mut back = 0;
    while step > 0 && back < SPEECH.len() && speech_step(step - 1) {
        step -= 1;
        back += 1;
    }
    Some(step * SPEECH_STEP_MS)
}

/// Whether the preview blinks at this moment: at the end of every blink interval.
pub fn blinking_at(ms: u32, blink: Option<Blink>) -> bool {
    blink.is_some_and(|b| {
        b.interval_ms > b.duration_ms && ms % b.interval_ms >= b.interval_ms - b.duration_ms
    })
}

/// Where the live preview's voice comes from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Speech {
    /// Made-up bursts of speech that repeat every few seconds.
    #[default]
    MadeUp,
    /// The streamer's own microphone: when the speech going on now began (in the preview's
    /// milliseconds), how loud the voice is now, and its loudest in the last
    /// [`SCREAM_HOLD_MS`], each 0 to 1.
    Heard {
        started: Option<u32>,
        level: f32,
        peak: f32,
    },
}

impl Speech {
    /// Whether the avatar talks at this moment.
    pub fn talking(self, ms: u32) -> bool {
        self.started(ms).is_some()
    }

    /// When the speech going on at this moment began.
    pub fn started(self, ms: u32) -> Option<u32> {
        match self {
            Speech::MadeUp => talk_started(ms),
            Speech::Heard { started, .. } => started.filter(|s| *s <= ms),
        }
    }

    /// The vowel the mouth makes: round all five for made-up speech, none for a heard voice,
    /// whose vowels only the overlay hears.
    pub fn vowel(self, ms: u32) -> Option<fluxtuber_format::Vowel> {
        match self {
            Speech::MadeUp => Some(vowel_at(ms)),
            Speech::Heard { .. } => None,
        }
    }

    /// How high the avatar jumps at this moment, in canvas pixels.
    pub fn lift(self, ms: u32, bounce: Option<Bounce>) -> f32 {
        match self {
            Speech::MadeUp => lift_at(ms, bounce),
            Speech::Heard { level, .. } => lift_with(self.started(ms), ms, bounce, |_| level),
        }
    }

    /// Whether the avatar screams at this moment.
    pub fn screaming(self, ms: u32, scream: Option<Scream>) -> bool {
        match self {
            Speech::MadeUp => screaming_at(ms, scream),
            Speech::Heard { peak, .. } => {
                self.talking(ms) && scream.is_some_and(|s| peak >= s.level)
            }
        }
    }
}

/// How high the avatar jumps at this moment, in canvas pixels, the way the overlay does it:
/// once at the start of every burst of speech, again and again while it lasts, or with a
/// made-up loudness that rises and falls like a voice.
pub fn lift_at(ms: u32, bounce: Option<Bounce>) -> f32 {
    lift_with(talk_started(ms), ms, bounce, made_up_loudness)
}

/// The jump for speech that began at `start`, with `loudness` from how long it has gone on.
fn lift_with(
    start: Option<u32>,
    ms: u32,
    bounce: Option<Bounce>,
    loudness: impl Fn(u32) -> f32,
) -> f32 {
    let (Some(b), Some(start)) = (bounce, start) else {
        return 0.0;
    };
    if b.duration_ms == 0 {
        return 0.0;
    }
    let t = (ms - start) as f32 / b.duration_ms as f32;
    match b.kind {
        BounceKind::Start if t >= 1.0 => 0.0,
        BounceKind::Start => (std::f32::consts::PI * t).sin() * b.height_px,
        BounceKind::Rhythm => (std::f32::consts::PI * t.fract()).sin() * b.height_px,
        BounceKind::Loudness => loudness(ms - start) * b.height_px,
    }
}

/// The avatar's height, as a share, `ms` into the preview when it squashes by `amount` on every
/// blink, the way the overlay's bounce.js does it: down to 1 / (1 + amount) as the blink starts,
/// up to 1 + amount a quarter of a second later, and back to 1 a tenth of a second after that.
pub fn squish_at(ms: u32, blink: Option<Blink>, amount: f32) -> f32 {
    const UP_MS: f32 = 250.0;
    const BACK_MS: f32 = 100.0;
    let Some(b) = blink.filter(|b| b.interval_ms > b.duration_ms) else {
        return 1.0;
    };
    // Blinks start at the end of every interval, `duration_ms` before it ends.
    let since = (ms + b.duration_ms) % b.interval_ms;
    let t = since as f32;
    let high = 1.0 + amount;
    let ease = |x: f32| (std::f32::consts::FRAC_PI_2 * x).sin();
    if ms + b.duration_ms < b.interval_ms || t >= UP_MS + BACK_MS {
        1.0
    } else if t < UP_MS {
        1.0 / high + (high - 1.0 / high) * ease(t / UP_MS)
    } else {
        high + (1.0 - high) * ease((t - UP_MS) / BACK_MS)
    }
}

/// How long screaming lasts after the voice was last loud enough, in milliseconds, as in the
/// overlay: short dips between loud syllables do not end it.
pub const SCREAM_HOLD_MS: u32 = 300;

/// Whether the preview screams at this moment: the made-up loudness was at the scream level
/// within the last [`SCREAM_HOLD_MS`] of the current burst of speech.
pub fn screaming_at(ms: u32, scream: Option<Scream>) -> bool {
    let (Some(s), Some(start)) = (scream, talk_started(ms)) else {
        return false;
    };
    let from = ms.saturating_sub(SCREAM_HOLD_MS).max(start);
    (from..=ms)
        .step_by(10)
        .any(|at| made_up_loudness(at - start) >= s.level)
}

/// How far a screaming avatar is shaken at this moment, in canvas pixels, as in the overlay:
/// two quick waves that never line up, so it looks like trembling rather than a swing.
pub fn shake_at(ms: f32, shake_px: f32) -> (f32, f32) {
    (
        shake_px * (ms / 23.0).sin(),
        shake_px * (ms / 17.0 + 1.0).sin(),
    )
}

/// A pretend voice level between 0.3 and 1 for the preview, changing a few times a second.
fn made_up_loudness(since_start_ms: u32) -> f32 {
    let wave = (since_start_ms as f32 / 90.0).sin().abs();
    0.3 + 0.7 * wave
}

#[cfg(test)]
mod tests;
