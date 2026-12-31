//! Parts whose picture leans from side to side on its own (`twist`), like a plant in the wind
//! or jelly: each row of the picture turns round one point of it, the top row the most and the
//! bottom row not at all, so the bottom stays put while the top swings.

use serde::{Deserialize, Serialize};

/// How a part's picture leans.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Twist {
    /// How far the top row turns at most, in degrees; negative starts the other way.
    pub deg: f32,
    /// How long one swing there and back takes, in milliseconds.
    #[serde(default = "period_ms")]
    pub period_ms: u32,
    /// The point the rows turn round, as a share of the picture's width and height from its
    /// top left corner: 0.5 and 0.5 is the middle.
    #[serde(default = "middle")]
    pub x: f32,
    #[serde(default = "middle")]
    pub y: f32,
}

/// The most the top row turns either way.
pub const MAX_TWIST_DEG: f32 = 90.0;
/// Shortest and longest swing, in milliseconds.
pub const TWIST_MS: std::ops::RangeInclusive<u32> = 100..=60_000;

fn period_ms() -> u32 {
    2_000
}

fn middle() -> f32 {
    0.5
}

impl Default for Twist {
    fn default() -> Self {
        Self {
            deg: 10.0,
            period_ms: period_ms(),
            x: middle(),
            y: middle(),
        }
    }
}

impl Twist {
    /// Whether every number is in range.
    pub fn is_valid(&self) -> bool {
        let share = |n: f32| n.is_finite() && (0.0..=1.0).contains(&n);
        self.deg.is_finite()
            && self.deg.abs() <= MAX_TWIST_DEG
            && TWIST_MS.contains(&self.period_ms)
            && share(self.x)
            && share(self.y)
    }

    /// How far the top row is turned `seconds` into the swing, in degrees.
    pub fn top_deg_at(&self, seconds: f64) -> f32 {
        let phase = std::f64::consts::TAU * seconds * 1000.0 / f64::from(self.period_ms.max(1));
        (f64::from(self.deg) * phase.sin()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_read_and_check() {
        let read: Twist = serde_json::from_str(r#"{"deg": 10}"#).expect("defaults");
        assert_eq!(read, Twist::default());
        assert!(read.is_valid());
        for broken in [
            Twist {
                deg: 120.0,
                ..Twist::default()
            },
            Twist {
                period_ms: 10,
                ..Twist::default()
            },
            Twist {
                x: 1.5,
                ..Twist::default()
            },
        ] {
            assert!(!broken.is_valid(), "{broken:?}");
        }
    }

    #[test]
    fn the_top_swings_both_ways() {
        let t = Twist::default();
        assert!(t.top_deg_at(0.0).abs() < 1e-6);
        assert!((t.top_deg_at(0.5) - 10.0).abs() < 1e-4, "a quarter swing");
        assert!((t.top_deg_at(1.5) + 10.0).abs() < 1e-4, "three quarters");
    }
}
