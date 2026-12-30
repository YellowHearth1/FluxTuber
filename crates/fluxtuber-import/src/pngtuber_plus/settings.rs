//! PNGTuber Plus's own settings file (`settings.pngtp`, JSON, kept apart from the avatar's
//! `.save`). Two things in it change how an avatar moves, and they come along when the file is
//! packed in one zip with the save:
//!
//! - the blink: after a blink Plus waits `420 · blinkSpeed` frames (skipping the wait a quarter
//!   of the time), then blinks with a chance of `1 / blinkChance` on every frame at 60 a
//!   second, and keeps the eyes shut for 12 frames;
//! - the jump on talking: it starts at `bounce` pixels a second upwards and falls back with
//!   `gravity` pixels a second squared, so it rises `bounce² / (2 · gravity)` pixels and lasts
//!   `2 · bounce / gravity` seconds;
//! - `bounceOnCostumeChange`: a jump when the costume changes;
//! - `filtering` ("anti-aliasing" in Plus): off, Plus draws its pictures with sharp square pixels
//!   (Godot's project default, nearest), which is FluxTuber's `pixel_art`.
//!
//! The costume keys are the streamer's settings, never part of an avatar file, so they are
//! not brought over.

use fluxtuber_format::AvatarArchive;
use serde_json::{Map, Value};

/// Frames a second Plus counts in.
const FPS: f64 = 60.0;

/// Applies the blink, the jump and the jump on a costume change from a settings file to an
/// avatar made from a save. A file that is not a settings object changes nothing.
pub fn apply(archive: &mut AvatarArchive, settings: &[u8]) {
    let Ok(root) = serde_json::from_slice::<Map<String, Value>>(settings) else {
        return;
    };
    let num = |key: &str| {
        root.get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
    };
    let effects = &mut archive.manifest.effects;
    if let Some(blink) = effects.blink.as_mut() {
        let speed = num("blinkSpeed").unwrap_or(1.0).max(0.0);
        let chance = num("blinkChance").unwrap_or(200.0).max(1.0);
        let seconds = 0.75 * 420.0 * speed / FPS + chance / FPS;
        let interval = (seconds * 1000.0).round().clamp(400.0, 600_000.0) as u32;
        blink.interval_ms = interval;
        blink.duration_ms = (12.0 * 1000.0 / FPS).round() as u32;
    }
    if let (Some(bounce), Some(v), Some(g)) = (
        effects.bounce_on_talk.as_mut(),
        num("bounce"),
        num("gravity"),
    ) && v >= 0.0
        && g > 0.0
    {
        bounce.height_px = ((v * v / (2.0 * g)).min(1000.0) * 100.0).round() as f32 / 100.0;
        bounce.duration_ms = ((2.0 * v / g) * 1000.0).round().min(10_000.0) as u32;
    }
    if let Some(on) = root.get("bounceOnCostumeChange").and_then(Value::as_bool) {
        effects.bounce_on_mood = on;
    }
    if let Some(smooth) = root.get("filtering").and_then(Value::as_bool) {
        effects.pixel_art = !smooth;
    }
}
