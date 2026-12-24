//! Parts that are knocked back when a thrown thing hits the avatar (`hit`): pushed away from
//! the thrower and turned a little, then back, like a hat that is bumped.

use serde::{Deserialize, Serialize};

/// How a part is knocked back by a hit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    /// How far the part is pushed away from the thrower, in canvas pixels.
    #[serde(default = "push_px")]
    pub push_px: f32,
    /// How far it turns away from the thrower, in degrees.
    #[serde(default)]
    pub turn_deg: f32,
    /// How long the knock and the way back take, in milliseconds.
    #[serde(default = "hit_ms")]
    pub duration_ms: u32,
}

/// Shortest and longest knock back, in milliseconds.
pub const HIT_MS: std::ops::RangeInclusive<u32> = 50..=3_000;
/// The most a part turns when hit, either way.
pub const MAX_HIT_TURN: f32 = 90.0;

fn push_px() -> f32 {
    12.0
}

fn hit_ms() -> u32 {
    400
}

impl Default for Hit {
    fn default() -> Self {
        Self {
            push_px: push_px(),
            turn_deg: 0.0,
            duration_ms: hit_ms(),
        }
    }
}

impl Hit {
    /// Whether every number is in range; `max_push` is the canvas's longest side.
    pub fn is_valid(&self, max_push: f32) -> bool {
        self.push_px.is_finite()
            && (0.0..=max_push).contains(&self.push_px)
            && self.turn_deg.is_finite()
            && self.turn_deg.abs() <= MAX_HIT_TURN
            && HIT_MS.contains(&self.duration_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_out_of_range_are_refused() {
        assert!(Hit::default().is_valid(100.0));
        let far = Hit {
            push_px: 200.0,
            ..Hit::default()
        };
        assert!(!far.is_valid(100.0));
        let turned = Hit {
            turn_deg: -91.0,
            ..Hit::default()
        };
        assert!(!turned.is_valid(1000.0));
        let slow = Hit {
            duration_ms: 10,
            ..Hit::default()
        };
        assert!(!slow.is_valid(1000.0));
        let read: Hit = serde_json::from_str("{}").expect("defaults");
        assert_eq!(read, Hit::default());
    }
}
