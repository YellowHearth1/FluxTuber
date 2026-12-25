//! When the microphone in the program counts someone as talking: the same rules as the
//! microphone page in the browser (assets/mic.js), so a threshold means the same in both.

/// Loudness as 0 (−60 dB and below) to 1 (full scale), from the root mean square of samples.
pub fn level(rms: f32) -> f32 {
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// How far above the threshold a level is, from 0 at the threshold to 1 at full loudness: the
/// loudness the overlay is sent while talking.
/// A loudness above the threshold as one of the 16 steps a friend's room takes.
pub fn step(above: f32) -> u8 {
    (above.clamp(0.0, 1.0) * 15.0).round() as u8
}

pub fn above(level: f32, threshold: f32) -> f32 {
    if threshold >= 1.0 {
        return 0.0;
    }
    ((level - threshold) / (1.0 - threshold)).clamp(0.0, 1.0)
}

/// Talking starts when the level reaches the threshold and ends `hold_ms` after it was last
/// loud enough. With push-to-talk only while the talk key is held; muted never.
#[derive(Debug, Clone)]
pub struct Gate {
    pub threshold: f32,
    pub hold_ms: u64,
    pub push_to_talk: bool,
    pub held: bool,
    pub muted: bool,
    talking: bool,
    last_loud_ms: u64,
}

impl Gate {
    /// A quiet gate with these settings.
    pub fn new(threshold: f32, hold_ms: u64, push_to_talk: bool) -> Self {
        Self {
            threshold,
            hold_ms,
            push_to_talk,
            held: false,
            muted: false,
            talking: false,
            last_loud_ms: 0,
        }
    }

    /// Talking now.
    pub fn talking(&self) -> bool {
        self.talking
    }

    /// Takes one level measured at `now_ms`; returns the new state when it changed.
    pub fn feed(&mut self, level: f32, now_ms: u64) -> Option<bool> {
        let allowed = !self.muted && (!self.push_to_talk || self.held);
        let loud = allowed && level >= self.threshold;
        if loud {
            self.last_loud_ms = now_ms;
        }
        let talking = loud
            || (self.talking
                && allowed
                && now_ms.saturating_sub(self.last_loud_ms) <= self.hold_ms);
        (talking != self.talking).then(|| {
            self.talking = talking;
            talking
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_microphone_page() {
        assert_eq!(level(1.0), 1.0);
        assert_eq!(level(0.0), 0.0);
        assert!((level(0.001) - 0.0).abs() < 1e-4, "−60 dB");
        assert!((level(0.1) - 2.0 / 3.0).abs() < 1e-4, "−20 dB");
        assert_eq!(above(0.35, 0.35), 0.0);
        assert!((above(0.675, 0.35) - 0.5).abs() < 1e-4);
        assert_eq!(above(0.9, 1.0), 0.0);
    }

    #[test]
    fn talking_holds_a_moment_and_obeys_the_keys() {
        let mut g = Gate::new(0.4, 300, false);
        assert_eq!(g.feed(0.2, 0), None);
        assert_eq!(g.feed(0.5, 10), Some(true));
        assert_eq!(g.feed(0.1, 200), None, "still within the hold");
        assert_eq!(g.feed(0.1, 320), Some(false));
        g.muted = true;
        assert_eq!(g.feed(0.9, 400), None, "muted never talks");
        let mut p = Gate::new(0.4, 300, true);
        assert_eq!(p.feed(0.9, 0), None, "push-to-talk waits for the key");
        p.held = true;
        assert_eq!(p.feed(0.9, 10), Some(true));
        p.held = false;
        assert_eq!(p.feed(0.9, 20), Some(false), "letting go stops at once");
    }
}
