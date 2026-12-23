//! Parts that trail behind the avatar's movement (`drag`): the picture catches up with where it
//! should be a moment later, and can stretch along the way, like hair or a tail.

use serde::{Deserialize, Serialize};

/// How a part trails behind: it closes most of the gap to where it should be within
/// `follow_ms`, and grows longer by `stretch` of its height for every 100 canvas pixels it is
/// behind (up to [`MAX_DRAG_STRETCH_SHARE`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Drag {
    /// The time in which the part closes about two thirds of the gap, in milliseconds.
    #[serde(default = "follow_ms")]
    pub follow_ms: u32,
    /// How much longer the picture grows per 100 canvas pixels of lag; 0 keeps its shape.
    #[serde(default)]
    pub stretch: f32,
    /// How far the part turns while it is behind, in degrees per 100 canvas pixels of lag
    /// across plus down (up to [`MAX_DRAG_TURN_DEG`] either way); 0 keeps it straight.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f32,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// Shortest and longest catching up, in milliseconds.
pub const DRAG_MS: std::ops::RangeInclusive<u32> = 10..=5_000;
/// Largest `stretch` a part may have.
pub const MAX_DRAG_STRETCH: f32 = 10.0;
/// Largest `turn` a part may have, either way.
pub const MAX_DRAG_TURN: f32 = 360.0;
/// The most a trailing part turns, either way, however far behind it is.
pub const MAX_DRAG_TURN_DEG: f32 = 90.0;
/// The most a trailing picture grows, as a share of its height, however far behind it is.
pub const MAX_DRAG_STRETCH_SHARE: f32 = 0.6;

fn follow_ms() -> u32 {
    150
}

impl Drag {
    /// Whether every number is in range.
    pub fn is_valid(&self) -> bool {
        DRAG_MS.contains(&self.follow_ms)
            && self.stretch.is_finite()
            && (0.0..=MAX_DRAG_STRETCH).contains(&self.stretch)
            && self.turn.is_finite()
            && self.turn.abs() <= MAX_DRAG_TURN
    }

    /// How far the part turns when it is `lag` canvas pixels behind, across and down, in
    /// degrees. The overlay's `motion.js` counts the same.
    pub fn turn_at(&self, lag: (f32, f32)) -> f32 {
        (self.turn * (lag.0 + lag.1) / 100.0).clamp(-MAX_DRAG_TURN_DEG, MAX_DRAG_TURN_DEG)
    }

    /// How much longer the picture is when it is `lag_px` canvas pixels behind: a share of its
    /// height, from 0 to [`MAX_DRAG_STRETCH_SHARE`]. The overlay's `motion.js` counts the same.
    pub fn stretch_at(&self, lag_px: f32) -> f32 {
        (self.stretch * lag_px.abs() / 100.0).clamp(0.0, MAX_DRAG_STRETCH_SHARE)
    }
}

/// One step of trailing: the point `at` moves towards `target` over `dt_ms`, closing the gap as
/// a part with `follow_ms` would, whatever the frame rate. The overlay counts the same.
pub fn follow(at: (f32, f32), target: (f32, f32), dt_ms: f32, follow_ms: u32) -> (f32, f32) {
    let keep = (-dt_ms.max(0.0) / follow_ms.max(1) as f32).exp();
    (
        target.0 + (at.0 - target.0) * keep,
        target.1 + (at.1 - target.1) * keep,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailing_part_closes_the_gap_the_same_at_any_frame_rate() {
        let one = follow((0.0, 0.0), (100.0, -50.0), 150.0, 150);
        let mut many = (0.0, 0.0);
        for _ in 0..10 {
            many = follow(many, (100.0, -50.0), 15.0, 150);
        }
        assert!((one.0 - many.0).abs() < 0.01 && (one.1 - many.1).abs() < 0.01);
        // About two thirds of the way after one `follow_ms`.
        assert!((one.0 - 63.2).abs() < 0.1, "{one:?}");
    }

    #[test]
    fn the_stretch_grows_with_the_lag_up_to_a_limit() {
        let d = Drag {
            follow_ms: 100,
            stretch: 0.5,
            turn: 0.0,
        };
        assert_eq!(d.stretch_at(0.0), 0.0);
        assert!((d.stretch_at(-40.0) - 0.2).abs() < 1e-6);
        assert_eq!(d.stretch_at(1000.0), MAX_DRAG_STRETCH_SHARE);
    }

    #[test]
    fn the_turn_follows_the_lag_up_to_a_limit() {
        let d = Drag {
            follow_ms: 100,
            stretch: 0.0,
            turn: 30.0,
        };
        assert_eq!(d.turn_at((0.0, 0.0)), 0.0);
        assert!((d.turn_at((10.0, 30.0)) - 12.0).abs() < 1e-5);
        assert!((d.turn_at((0.0, -20.0)) + 6.0).abs() < 1e-5);
        assert_eq!(d.turn_at((0.0, 1000.0)), MAX_DRAG_TURN_DEG);
    }

    #[test]
    fn numbers_out_of_range_are_refused() {
        let turning = Drag {
            follow_ms: 150,
            stretch: 0.0,
            turn: 400.0,
        };
        assert!(!turning.is_valid());
        assert!(
            Drag {
                follow_ms: 150,
                stretch: 0.0,
                turn: 0.0
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 0,
                stretch: 0.0,
                turn: 0.0
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 150,
                stretch: f32::NAN,
                turn: 0.0
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 150,
                stretch: -1.0,
                turn: 0.0
            }
            .is_valid()
        );
    }
}
