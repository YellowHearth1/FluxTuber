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
    /// How springy the part is, from 0 (it only catches up) to [`MAX_DRAG_SPRING`] (it swings
    /// past where it belongs and back a few times before it settles).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spring: f32,
    /// The part stays where it belongs and only turns and stretches as far as it would while
    /// behind: hair or a ribbon that tilts with the avatar's speed without lagging. Things
    /// hanging from it stay too.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stay: bool,
    /// The most the part turns one way (counter-clockwise, negative degrees) and the other
    /// (clockwise), from −[`MAX_DRAG_TURN_DEG`] to [`MAX_DRAG_TURN_DEG`]; `None` for that cap.
    /// A tail that may swing far one way and barely the other. Older readers ignore them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_min: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_max: Option<f32>,
    /// The avatar's jump does not make the part trail: it moves up and down with the avatar
    /// as if it were fixed, and only shaking and its parents' sway leave it behind.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ignore_jump: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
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
/// Largest `spring` a part may have. At 1 a spring would never settle.
pub const MAX_DRAG_SPRING: f32 = 0.95;
/// The longest step of the spring's sums, in milliseconds; a longer frame is split into
/// steps this long, so the swing looks the same at any frame rate.
pub const SPRING_STEP_MS: f32 = 4.0;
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
            && self.spring.is_finite()
            && (0.0..=MAX_DRAG_SPRING).contains(&self.spring)
            && self.turn_range().0 <= self.turn_range().1
            && [self.turn_min, self.turn_max]
                .iter()
                .flatten()
                .all(|d| d.is_finite() && d.abs() <= MAX_DRAG_TURN_DEG)
    }

    /// The least and the most the part turns, in degrees.
    pub fn turn_range(&self) -> (f32, f32) {
        (
            self.turn_min.unwrap_or(-MAX_DRAG_TURN_DEG),
            self.turn_max.unwrap_or(MAX_DRAG_TURN_DEG),
        )
    }

    /// How far the part is drawn away from where it belongs when it is `lag` behind: the lag
    /// itself, or nothing for a part that stays. The overlay's `motion.js` counts the same.
    pub fn shift(&self, lag: (f32, f32)) -> (f32, f32) {
        if self.stay { (0.0, 0.0) } else { lag }
    }

    /// How far the part turns when it is `lag` canvas pixels behind, across and down, in
    /// degrees. The overlay's `motion.js` counts the same.
    pub fn turn_at(&self, lag: (f32, f32)) -> f32 {
        let (least, most) = self.turn_range();
        let turn =
            (self.turn * (lag.0 + lag.1) / 100.0).clamp(-MAX_DRAG_TURN_DEG, MAX_DRAG_TURN_DEG);
        if least <= most {
            turn.clamp(least, most)
        } else {
            turn
        }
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

/// Where a trailing part is and how fast it moves, in canvas pixels and pixels a millisecond.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Swing {
    /// Where it is.
    pub at: (f32, f32),
    /// How fast it moves; always zero for a part without a spring.
    pub speed: (f32, f32),
}

/// One step of trailing with a spring: the part is pulled towards `target` and slowed down,
/// so with `spring` above 0 it swings past and back. With `spring` 0 it is [`follow`]. The
/// overlay's `motion.js` counts the same.
pub fn swing(now: Swing, target: (f32, f32), dt_ms: f32, drag: &Drag) -> Swing {
    if drag.spring <= 0.0 {
        return Swing {
            at: follow(now.at, target, dt_ms, drag.follow_ms),
            speed: (0.0, 0.0),
        };
    }
    // Twice the inverse of `follow_ms`: a spring that only just does not swing (`spring` 0)
    // then covers about as much of the gap in `follow_ms` as `follow` does.
    let pull = 2.0 / drag.follow_ms.max(1) as f32;
    let damping = 2.0 * (1.0 - drag.spring.clamp(0.0, MAX_DRAG_SPRING)) * pull;
    let dt = dt_ms.clamp(0.0, 1000.0);
    let steps = (dt / SPRING_STEP_MS).ceil().max(1.0);
    let h = dt / steps;
    let (mut at, mut speed) = (now.at, now.speed);
    for _ in 0..steps as u32 {
        speed.0 += (pull * pull * (target.0 - at.0) - damping * speed.0) * h;
        speed.1 += (pull * pull * (target.1 - at.1) - damping * speed.1) * h;
        at.0 += speed.0 * h;
        at.1 += speed.1 * h;
    }
    Swing { at, speed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn springy(spring: f32) -> Drag {
        Drag {
            follow_ms: 150,
            stretch: 0.0,
            turn: 0.0,
            spring,
            stay: false,
            turn_min: None,
            turn_max: None,
            ignore_jump: false,
        }
    }

    #[test]
    fn without_a_spring_a_swing_is_a_plain_follow() {
        let still = Swing::default();
        let s = swing(still, (100.0, 0.0), 150.0, &springy(0.0));
        assert_eq!(s.at, follow((0.0, 0.0), (100.0, 0.0), 150.0, 150));
        assert_eq!(s.speed, (0.0, 0.0));
    }

    #[test]
    fn a_springy_part_swings_past_and_settles() {
        let d = springy(0.7);
        let mut s = Swing::default();
        let mut furthest: f32 = 0.0;
        for _ in 0..200 {
            s = swing(s, (100.0, 0.0), 16.0, &d);
            furthest = furthest.max(s.at.0);
        }
        assert!(furthest > 110.0, "it should swing past: {furthest}");
        assert!(
            (s.at.0 - 100.0).abs() < 0.5 && s.speed.0.abs() < 0.01,
            "{s:?}"
        );
        // A spring that only just does not swing never goes past.
        let mut calm = Swing::default();
        for _ in 0..200 {
            calm = swing(calm, (100.0, 0.0), 16.0, &springy(0.01));
            assert!(calm.at.0 < 100.5, "{calm:?}");
        }
    }

    #[test]
    fn a_swing_looks_the_same_at_any_frame_rate() {
        let d = springy(0.6);
        let one = swing(Swing::default(), (100.0, -40.0), 160.0, &d);
        let mut many = Swing::default();
        for _ in 0..10 {
            many = swing(many, (100.0, -40.0), 16.0, &d);
        }
        // The overlay's motion.js gives the same (tools/overlay/drag_check.js).
        assert!((one.at.0 - 100.4726).abs() < 0.01 && (one.at.1 + 40.1891).abs() < 0.01);
        assert!((one.speed.0 - 0.5672).abs() < 0.001, "{one:?}");
        assert!((one.at.0 - many.at.0).abs() < 1.0, "{one:?} {many:?}");
        assert!((one.at.1 - many.at.1).abs() < 1.0, "{one:?} {many:?}");
    }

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
            spring: 0.0,
            stay: false,
            turn_min: None,
            turn_max: None,
            ignore_jump: false,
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
            spring: 0.0,
            stay: false,
            turn_min: None,
            turn_max: None,
            ignore_jump: false,
        };
        assert_eq!(d.turn_at((0.0, 0.0)), 0.0);
        assert!((d.turn_at((10.0, 30.0)) - 12.0).abs() < 1e-5);
        assert!((d.turn_at((0.0, -20.0)) + 6.0).abs() < 1e-5);
        assert_eq!(d.turn_at((0.0, 1000.0)), MAX_DRAG_TURN_DEG);
        // Its own limits, one each way, inside the cap.
        let limited = Drag {
            turn_min: Some(-76.0),
            turn_max: Some(6.0),
            ..d
        };
        assert!(limited.is_valid());
        assert_eq!(limited.turn_at((0.0, 1000.0)), 6.0);
        assert_eq!(limited.turn_at((0.0, -1000.0)), -76.0);
        assert!((limited.turn_at((0.0, -20.0)) + 6.0).abs() < 1e-5);
        let json = serde_json::to_value(limited).expect("json");
        assert_eq!(
            (json["turn_min"].as_f64(), json["turn_max"].as_f64()),
            (Some(-76.0), Some(6.0))
        );
        assert!(
            serde_json::to_value(d)
                .expect("json")
                .get("turn_min")
                .is_none()
        );
        // The wrong way round or past the cap is refused.
        assert!(
            !Drag {
                turn_min: Some(10.0),
                turn_max: Some(-10.0),
                ..d
            }
            .is_valid()
        );
        assert!(
            !Drag {
                turn_max: Some(120.0),
                ..d
            }
            .is_valid()
        );
    }

    #[test]
    fn a_part_that_stays_is_drawn_where_it_belongs() {
        let mut d = springy(0.0);
        assert_eq!(d.shift((3.0, -2.0)), (3.0, -2.0));
        d.stay = true;
        assert_eq!(d.shift((3.0, -2.0)), (0.0, 0.0));
        let json = serde_json::to_value(d).expect("json");
        assert_eq!(json["stay"], true);
        let back: Drag = serde_json::from_value(json).expect("reads back");
        assert_eq!(back, d);
        let plain = serde_json::to_value(springy(0.0)).expect("json");
        assert!(
            plain.get("stay").is_none(),
            "not written when false: {plain}"
        );
    }

    #[test]
    fn numbers_out_of_range_are_refused() {
        let turning = Drag {
            follow_ms: 150,
            stretch: 0.0,
            turn: 400.0,
            spring: 0.0,
            stay: false,
            turn_min: None,
            turn_max: None,
            ignore_jump: false,
        };
        assert!(!turning.is_valid());
        assert!(
            !springy(1.0).is_valid() && !springy(-0.1).is_valid() && !springy(f32::NAN).is_valid()
        );
        assert!(springy(MAX_DRAG_SPRING).is_valid());
        assert!(
            Drag {
                follow_ms: 150,
                stretch: 0.0,
                turn: 0.0,
                spring: 0.0,
                stay: false,
                turn_min: None,
                turn_max: None,
                ignore_jump: false,
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 0,
                stretch: 0.0,
                turn: 0.0,
                spring: 0.0,
                stay: false,
                turn_min: None,
                turn_max: None,
                ignore_jump: false,
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 150,
                stretch: f32::NAN,
                turn: 0.0,
                spring: 0.0,
                stay: false,
                turn_min: None,
                turn_max: None,
                ignore_jump: false,
            }
            .is_valid()
        );
        assert!(
            !Drag {
                follow_ms: 150,
                stretch: -1.0,
                turn: 0.0,
                spring: 0.0,
                stay: false,
                turn_min: None,
                turn_max: None,
                ignore_jump: false,
            }
            .is_valid()
        );
    }
}
