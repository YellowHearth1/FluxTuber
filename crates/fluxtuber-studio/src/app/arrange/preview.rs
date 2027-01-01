//! The whole avatar in the live preview of «Розставити частини»: its jump, its shake when it
//! screams, its squash on blinking, and how often the preview needs the clock.

use std::time::Duration;

use super::Arrange;
use crate::arrange;

/// How often the live preview looks at the clock while the avatar jumps, in milliseconds: a
/// smooth jump needs about 25 frames a second.
const PREVIEW_JUMP_TICK_MS: u64 = 40;
/// How often it looks otherwise: speech changes every 150 ms and a blink lasts about as long,
/// so a slower clock shows the same and redraws the window far less often.
const PREVIEW_CALM_TICK_MS: u64 = 150;

impl Arrange {
    /// How often the live preview needs the clock now: often only while the avatar jumps.
    pub fn preview_tick(&self) -> Duration {
        // Swaying, turning, rocking and breathing parts, a jump and hopping parts move every frame.
        let hopping = self.preview
            && self.speech().talking(self.clock_ms)
            && self.parts.iter().any(|p| p.hop.is_some());
        let always = self.parts.iter().any(|p| {
            p.wobble.is_some()
                || p.spin.is_some()
                || p.rock.is_some()
                || p.breathe.is_some()
                || p.rainbow_ms.is_some()
                || p.sheet.is_some_and(|s| s.fps > 0.0)
        });
        let shaking = self.shake_now() != (0.0, 0.0);
        let squashing = self.squish_now() != 1.0;
        let moving =
            self.lift_now() > 0.0 || hopping || always || shaking || squashing || self.trailing();
        Duration::from_millis(if moving {
            PREVIEW_JUMP_TICK_MS
        } else {
            PREVIEW_CALM_TICK_MS
        })
    }

    /// How far the avatar is shaken in the live preview now, in canvas pixels: only while it
    /// screams.
    pub fn shake_now(&self) -> (f32, f32) {
        match self.fx.scream {
            Some(s) if self.look_now().for_parts(&self.parts).screaming => {
                arrange::shake_at(self.clock_ms as f32, s.shake_px)
            }
            _ => (0.0, 0.0),
        }
    }

    /// The share of its height the avatar has in the live preview now: below or above 1 just
    /// after a blink when it squashes on blinking, 1 otherwise.
    pub fn squish_now(&self) -> f32 {
        match (self.preview, self.fx.squish_on_blink) {
            (true, Some(s)) => arrange::squish_at(self.clock_ms, self.fx.blink, s),
            _ => 1.0,
        }
    }

    /// How high the avatar jumps in the live preview now, in canvas pixels.
    pub fn lift_now(&self) -> f32 {
        if self.preview {
            self.speech()
                .lift(self.clock_ms, self.effects().bounce_on_talk)
        } else {
            0.0
        }
    }
}
