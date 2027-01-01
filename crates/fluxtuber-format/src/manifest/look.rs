//! Parts that look where the streamer looks (`look`): moved, and turned if wanted, towards a
//! point that a face tracker or the mouse gives, like eyes that follow the head or a head that
//! turns with it. The point runs from -1 to 1 each way, 0 being straight ahead.

use serde::{Deserialize, Serialize};

/// How far a part follows the point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// How far the part moves sideways when the point is at the side, in canvas pixels; a
    /// negative number moves it the other way, as for something behind the face.
    #[serde(default)]
    pub x_px: f32,
    /// How far it moves up or down, in canvas pixels; negative moves it the other way.
    #[serde(default)]
    pub y_px: f32,
    /// How far it turns when the point is at the side, in degrees.
    #[serde(default)]
    pub turn_deg: f32,
    /// The part gets where it looks a moment later: it closes about two thirds of the way
    /// every `follow_ms` milliseconds (10 to 5000), like a head that turns after the eyes.
    /// `None` follows at once. Older readers ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_ms: Option<u32>,
    /// How far it turns when the point is at the bottom, in degrees (up turns it the other
    /// way), on top of `turn_deg`. Not written when 0; older readers ignore it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tilt_deg: f32,
    /// The point stays inside a circle: at a corner it is only as far out as at a side, so the
    /// part moves round, not to the corners of a square. Not written when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    /// How much bigger the part gets when the point is at the right side (smaller at the left)
    /// and at the bottom (smaller at the top), as a share of its size, −0.9 to 2 each. Not
    /// written when 0; older readers ignore them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub grow_x: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub grow_y: f32,
    /// The part grows the same whichever way the point goes, left or right, up or down, by
    /// how far it is from the middle. Not written when off; older readers grow one way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grow_even: bool,
}

/// The most a look shrinks or grows a part, as a share of its size.
pub const LOOK_GROW: std::ops::RangeInclusive<f32> = -0.9..=2.0;

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

/// The most a part turns to look.
pub const MAX_LOOK_TURN: f32 = 90.0;

impl Look {
    /// Whether every number is in range; `max_move` is the canvas's longest side.
    pub fn is_valid(&self, max_move: f32) -> bool {
        [self.x_px, self.y_px, self.turn_deg, self.tilt_deg]
            .iter()
            .all(|n| n.is_finite())
            && self.x_px.abs() <= max_move
            && self.y_px.abs() <= max_move
            && self.turn_deg.abs() <= MAX_LOOK_TURN
            && self.tilt_deg.abs() <= MAX_LOOK_TURN
            && LOOK_GROW.contains(&self.grow_x)
            && LOOK_GROW.contains(&self.grow_y)
            && self
                .follow_ms
                .is_none_or(|ms| super::drag::DRAG_MS.contains(&ms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_out_of_range_are_refused() {
        let eyes = Look {
            x_px: -12.0,
            y_px: 6.0,
            turn_deg: 0.0,
            follow_ms: None,
            round: false,
            tilt_deg: 0.0,
            grow_x: 0.0,
            grow_y: 0.0,
            grow_even: false,
        };
        assert!(eyes.is_valid(256.0));
        assert!(
            !Look {
                x_px: 300.0,
                ..eyes
            }
            .is_valid(256.0)
        );
        assert!(
            !Look {
                turn_deg: 91.0,
                ..eyes
            }
            .is_valid(256.0)
        );
        assert!(
            !Look {
                y_px: f32::NAN,
                ..eyes
            }
            .is_valid(256.0)
        );
        let read: Look = serde_json::from_str(r#"{"x_px": 4}"#).expect("defaults");
        assert_eq!(
            read,
            Look {
                x_px: 4.0,
                ..Look::default()
            }
        );
    }
}
