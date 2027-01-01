//! Parts that rock back and forth about their pivot on their own (`rock`), like a pendulum, a
//! hanging earring or a head that sways to music. The whole part turns, children with it; the
//! turn follows a sine, so it slows at each end.

use serde::{Deserialize, Serialize};

/// How a part rocks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rock {
    /// How far the part turns at most each way, in degrees; negative starts the other way.
    pub deg: f32,
    /// How long one rock there and back takes, in milliseconds.
    #[serde(default = "period_ms")]
    pub period_ms: u32,
}

/// The most a part rocks either way.
pub const MAX_ROCK_DEG: f32 = 90.0;
/// Shortest and longest rock, in milliseconds.
pub const ROCK_MS: std::ops::RangeInclusive<u32> = 100..=60_000;

fn period_ms() -> u32 {
    2_000
}

impl Default for Rock {
    fn default() -> Self {
        Self {
            deg: 10.0,
            period_ms: period_ms(),
        }
    }
}

impl Rock {
    /// Whether every number is in range.
    pub fn is_valid(&self) -> bool {
        self.deg.is_finite() && self.deg.abs() <= MAX_ROCK_DEG && ROCK_MS.contains(&self.period_ms)
    }

    /// How far the part is turned `seconds` into the rock, in degrees.
    pub fn deg_at(&self, seconds: f64) -> f32 {
        let phase = std::f64::consts::TAU * seconds * 1000.0 / f64::from(self.period_ms.max(1));
        (f64::from(self.deg) * phase.sin()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_read_and_check() {
        let read: Rock = serde_json::from_str(r#"{"deg": 10}"#).expect("defaults");
        assert_eq!(read, Rock::default());
        assert!(read.is_valid());
        for broken in [
            Rock {
                deg: 91.0,
                ..Rock::default()
            },
            Rock {
                deg: f32::NAN,
                ..Rock::default()
            },
            Rock {
                period_ms: 10,
                ..Rock::default()
            },
        ] {
            assert!(!broken.is_valid(), "{broken:?}");
        }
    }

    #[test]
    fn it_turns_along_a_sine() {
        let rock = Rock {
            deg: 20.0,
            period_ms: 4_000,
        };
        assert!(rock.deg_at(0.0).abs() < 1e-4);
        assert!(
            (rock.deg_at(1.0) - 20.0).abs() < 1e-4,
            "a quarter in: all the way"
        );
        assert!(
            rock.deg_at(2.0).abs() < 1e-3,
            "half way: back in the middle"
        );
        assert!((rock.deg_at(3.0) + 20.0).abs() < 1e-3, "then the other way");
    }
}
