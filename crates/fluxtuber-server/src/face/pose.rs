//! From the tracker's angles to how far the avatar leans and tilts.
//!
//! OpenSeeFace's first angle sits near ±180 when the head is level and its third near 90, so
//! both are moved to sit near 0 first. Every camera stands differently, so the streamer can
//! also tell FluxTuber how they sit when they sit straight («Сиджу прямо»), and the angles
//! count from there.

use serde::{Deserialize, Serialize};

/// Head angles in degrees, near 0 when looking straight at the camera.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// Up and down.
    pub pitch: f32,
    /// Left and right.
    pub yaw: f32,
    /// Head tilted to a shoulder.
    pub roll: f32,
}

/// Brings an angle into -180 to 180.
fn wrap(deg: f32) -> f32 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

impl Pose {
    /// The pose of OpenSeeFace's Euler angles.
    pub fn of_tracker(euler: [f32; 3]) -> Self {
        Self {
            pitch: wrap(euler[0] + 180.0),
            yaw: wrap(euler[1]),
            roll: wrap(euler[2] - 90.0),
        }
    }

    /// This pose counted from the streamer's straight one.
    pub fn from(self, straight: Pose) -> Self {
        Self {
            pitch: wrap(self.pitch - straight.pitch),
            yaw: wrap(self.yaw - straight.yaw),
            roll: wrap(self.roll - straight.roll),
        }
    }

    /// A step of the way to `next`, so the tracker's jitter does not shake the avatar.
    pub fn towards(self, next: Pose, share: f32) -> Self {
        Self {
            pitch: self.pitch + (next.pitch - self.pitch) * share,
            yaw: self.yaw + (next.yaw - self.yaw) * share,
            roll: self.roll + (next.roll - self.roll) * share,
        }
    }
}

/// The turn that gives the most lean; more turns the same.
const FULL_TURN_DEG: f32 = 30.0;
/// The most the avatar tilts, in degrees.
const MAX_TILT_DEG: f32 = 20.0;

/// How the avatar follows the head: `x` and `y` from -1 to 1 (the overlay turns them into a
/// few percent of the avatar's size), `tilt` in degrees.
pub fn lean(pose: Pose, strength: f32, mirror: bool) -> (f32, f32, f32) {
    let side = if mirror { -1.0 } else { 1.0 };
    let part = |deg: f32| (deg / FULL_TURN_DEG).clamp(-1.0, 1.0) * strength;
    let tilt = (pose.roll * side * strength).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
    (part(pose.yaw) * side, part(pose.pitch), tilt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_head_sits_near_zero() {
        let p = Pose::of_tracker([-178.0, 3.0, 92.0]);
        assert!((p.pitch - 2.0).abs() < 1e-4, "{p:?}");
        assert!((p.yaw - 3.0).abs() < 1e-4);
        assert!((p.roll - 2.0).abs() < 1e-4);
        let q = Pose::of_tracker([178.0, -3.0, 88.0]);
        assert!((q.pitch + 2.0).abs() < 1e-4, "across ±180: {q:?}");
    }

    #[test]
    fn straight_is_where_counting_starts() {
        let straight = Pose {
            pitch: 5.0,
            yaw: -4.0,
            roll: 1.0,
        };
        let now = Pose {
            pitch: 5.0,
            yaw: 26.0,
            roll: 1.0,
        };
        assert_eq!(
            now.from(straight),
            Pose {
                pitch: 0.0,
                yaw: 30.0,
                roll: 0.0
            }
        );
    }

    #[test]
    fn leaning_has_limits_and_follows_the_mirror() {
        let turned = Pose {
            pitch: -15.0,
            yaw: 60.0,
            roll: 40.0,
        };
        assert_eq!(lean(turned, 1.0, false), (1.0, -0.5, 20.0));
        assert_eq!(lean(turned, 1.0, true), (-1.0, -0.5, -20.0));
        assert_eq!(lean(turned, 0.5, false), (0.5, -0.25, 20.0));
        assert_eq!(lean(Pose::default(), 1.0, false), (0.0, 0.0, 0.0));
        let half = Pose::default().towards(turned, 0.5);
        assert_eq!(half.yaw, 30.0);
    }
}
