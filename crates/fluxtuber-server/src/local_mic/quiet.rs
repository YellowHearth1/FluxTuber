//! Measuring the quiet for the microphone in the program: the streamer says nothing for a few
//! seconds, and the threshold goes a little above the loudest sound heard meanwhile (a fan, a
//! computer, the street), so that sound no longer opens the mouth.

use std::time::{Duration, Instant};

use serde::Serialize;

use super::LocalMic;

/// How long FluxTuber listens to the quiet.
pub const LISTEN: Duration = Duration::from_secs(3);
/// How far above the loudest quiet sound the threshold goes, on the 0 to 1 loudness scale
/// (60 dB): 0.1 is 6 dB.
const MARGIN: f32 = 0.1;
/// The threshold measuring gives at least and at most: below, every breath would talk; above,
/// only shouting would.
const LOWEST: f32 = 0.1;
const HIGHEST: f32 = 0.85;
/// A measuring with no sound for this long after its end gives up: the microphone stopped.
const GIVE_UP: Duration = Duration::from_secs(2);

/// A measuring under way.
#[derive(Debug)]
pub(super) struct Measuring {
    loudest: f32,
    until: Instant,
}

/// How the last measuring ended, for the window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Measured {
    /// The loudest sound heard, 0 to 1.
    pub loudest: f64,
    /// The threshold it gave.
    pub threshold: f64,
}

/// Where measuring stands, for the window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct QuietView {
    pub measuring: bool,
    pub last: Option<Measured>,
}

/// The threshold for a room whose loudest quiet sound was `loudest`, in hundredths.
pub fn threshold_for(loudest: f32) -> f64 {
    let t = (loudest + MARGIN).clamp(LOWEST, HIGHEST);
    (f64::from(t) * 100.0).round() / 100.0
}

impl LocalMic {
    /// Starts listening to the quiet from now.
    pub fn measure_quiet(&self, now: Instant) {
        *self.quiet.lock().unwrap_or_else(|p| p.into_inner()) = Some(Measuring {
            loudest: 0.0,
            until: now + LISTEN,
        });
    }

    /// One loudness heard at `now` while the microphone listens. When a measuring ends with
    /// it, the new threshold, already saved.
    pub(super) fn hear_quiet(&self, level: f32, now: Instant) -> Option<f64> {
        let done = {
            let mut quiet = self.quiet.lock().unwrap_or_else(|p| p.into_inner());
            let m = quiet.as_mut()?;
            m.loudest = m.loudest.max(level);
            if now < m.until {
                return None;
            }
            quiet.take()?
        };
        let threshold = threshold_for(done.loudest);
        let mut settings = self.settings();
        settings.threshold = threshold;
        self.set(settings).ok()?;
        *self.last_quiet.lock().unwrap_or_else(|p| p.into_inner()) = Some(Measured {
            loudest: (f64::from(done.loudest) * 100.0).round() / 100.0,
            threshold,
        });
        Some(threshold)
    }

    /// Where measuring stands.
    pub fn quiet_view(&self) -> QuietView {
        let mut quiet = self.quiet.lock().unwrap_or_else(|p| p.into_inner());
        if quiet
            .as_ref()
            .is_some_and(|m| Instant::now() >= m.until + GIVE_UP)
        {
            *quiet = None;
        }
        QuietView {
            measuring: quiet.is_some(),
            last: *self.last_quiet.lock().unwrap_or_else(|p| p.into_inner()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_threshold_goes_a_little_above_the_room() {
        assert_eq!(threshold_for(0.25), 0.35);
        assert_eq!(threshold_for(0.0), 0.1, "a silent room still needs a voice");
        assert_eq!(
            threshold_for(0.95),
            0.85,
            "a loud room keeps a threshold one can reach"
        );
    }

    #[test]
    fn three_seconds_of_quiet_set_the_threshold() {
        let dir = tempfile::tempdir().expect("dir");
        let mic = LocalMic::open(dir.path()).expect("mic");
        assert_eq!(
            mic.hear_quiet(0.5, Instant::now()),
            None,
            "nothing measured"
        );
        let start = Instant::now();
        mic.measure_quiet(start);
        assert!(mic.quiet_view().measuring);
        assert_eq!(mic.hear_quiet(0.2, start + Duration::from_secs(1)), None);
        assert_eq!(mic.hear_quiet(0.3, start + Duration::from_secs(2)), None);
        assert_eq!(mic.hear_quiet(0.1, start + LISTEN), Some(0.4));
        let view = mic.quiet_view();
        assert!(!view.measuring);
        assert_eq!(
            view.last,
            Some(Measured {
                loudest: 0.3,
                threshold: 0.4
            })
        );
        assert_eq!(mic.settings().threshold, 0.4);
        let again = LocalMic::open(dir.path()).expect("mic");
        assert_eq!(again.settings().threshold, 0.4, "kept");
    }
}
