//! The live preview's own ear: while it is on, the preview talks, jumps and screams with the
//! streamer's voice from the microphone in the program, as the overlay would, instead of its
//! made-up speech.

use std::collections::VecDeque;

use crate::arrange::{SCREAM_HOLD_MS, Speech};

/// How often the preview asks for the microphone's loudness, in milliseconds.
pub const HEAR_EVERY_MS: u64 = 100;

/// What the preview has heard from the microphone.
#[derive(Debug, Default)]
pub struct Ear {
    /// The streamer ticked it.
    pub on: bool,
    /// When the voice was last loud enough to talk, in the preview's milliseconds.
    last_loud: Option<u32>,
    /// When the speech going on now began.
    started: Option<u32>,
    /// The latest loudness, 0 to 1.
    level: f32,
    /// Recent loudness readings, for a scream that holds a moment after the voice dips.
    recent: VecDeque<(u32, f32)>,
}

impl Ear {
    /// Takes a reading `level` at `now`. Speech starts once the voice reaches `threshold` and
    /// ends when it has stayed below it for `hold_ms`, as the microphone in the program says.
    pub fn hear(&mut self, now: u32, level: f32, threshold: f32, hold_ms: u32) {
        let level = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if level >= threshold {
            self.last_loud = Some(now);
            self.started.get_or_insert(now);
        } else if self
            .last_loud
            .is_none_or(|at| now.saturating_sub(at) > hold_ms)
        {
            self.started = None;
        }
        self.level = level;
        self.recent.push_back((now, level));
        while self
            .recent
            .front()
            .is_some_and(|(at, _)| now.saturating_sub(*at) > SCREAM_HOLD_MS)
        {
            self.recent.pop_front();
        }
    }

    /// Starts listening afresh, or stops.
    pub fn set(&mut self, on: bool) {
        *self = Self {
            on,
            ..Self::default()
        };
    }

    /// The preview's voice: heard while on, made up otherwise.
    pub fn speech(&self) -> Speech {
        if !self.on {
            return Speech::MadeUp;
        }
        Speech::Heard {
            started: self.started,
            level: self.level,
            peak: self.recent.iter().map(|(_, l)| *l).fold(0.0, f32::max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_starts_when_loud_and_ends_after_the_hold() {
        let mut ear = Ear::default();
        ear.set(true);
        ear.hear(0, 0.1, 0.35, 200);
        assert!(!ear.speech().talking(0));
        ear.hear(100, 0.6, 0.35, 200);
        assert_eq!(ear.speech().started(100), Some(100));
        // A short dip keeps the speech going.
        ear.hear(200, 0.1, 0.35, 200);
        ear.hear(300, 0.1, 0.35, 200);
        assert!(ear.speech().talking(300));
        ear.hear(400, 0.1, 0.35, 200);
        assert!(!ear.speech().talking(400));
    }

    #[test]
    fn a_loud_moment_screams_a_little_longer() {
        let scream = Some(fluxtuber_format::Scream {
            level: 0.8,
            shake_px: 0.0,
        });
        let mut ear = Ear::default();
        ear.set(true);
        ear.hear(0, 0.9, 0.35, 200);
        assert!(ear.speech().screaming(0, scream));
        ear.hear(100, 0.5, 0.35, 200);
        assert!(ear.speech().screaming(100, scream));
        ear.hear(500, 0.5, 0.35, 200);
        assert!(!ear.speech().screaming(500, scream));
    }

    #[test]
    fn off_it_makes_speech_up() {
        let ear = Ear::default();
        assert_eq!(ear.speech(), Speech::MadeUp);
    }
}
