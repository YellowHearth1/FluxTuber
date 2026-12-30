//! Trailing parts from PNGTuber Plus and PNGTuber Remix. Both move a sprite a share of the way
//! to where it should be on every drawn frame: `1 / drag` of the gap, at their usual 60 frames a
//! second. FluxTuber's [`Drag`] counts the same catching up in milliseconds. Both also stretch
//! a sprite by how fast it trails (`stretchAmount`) and turn it by that speed (`rotDrag` in
//! Plus, `rdragStr` degrees in Remix); FluxTuber stretches and turns by how far behind a part
//! is, which for a part catching up like this comes to `stretchAmount / drag` per 100 pixels and
//! `100 · rotDrag / drag` degrees per 100 pixels, times the efficiency Remix multiplies both by.
//! Plus is taken to turn as Remix does at full efficiency.
//!
//! A sprite that does not trail (`drag` 1 or less) still turns and stretches by its own speed:
//! by how far it moved since the frame before, the turn and the stretch each eased in by 0.15 of
//! the way a frame. A FluxTuber part that "stays" (`Drag::stay`) catching up with a
//! [`EASE_MS`] lag gives the same: steady at a speed, it is that speed times [`EASE_MS`] behind,
//! and the lag eases in just as the turn does. So such a sprite becomes a staying drag that turns
//! `100 · rotDrag · frame / EASE_MS` degrees and stretches `stretchAmount · frame / EASE_MS` per
//! 100 pixels.

use fluxtuber_format::manifest::{
    DRAG_MS, Drag, MAX_DRAG_STRETCH, MAX_DRAG_TURN, MAX_DRAG_TURN_DEG,
};

/// Frames a second both programs count their catching up in.
const FPS: f64 = 60.0;
/// The time in which a share of 0.15 a frame closes about two thirds of a gap, in milliseconds.
const EASE_MS: f64 = 103.0;

/// The [`Drag`] of a sprite with this `drag`, `stretchAmount` and turning by the trail (in
/// degrees), or `None` when it does not trail. `efficiency` is 1 for Plus and Remix's
/// `phys_eff / 200` for Remix.
pub(crate) fn of(drag: f64, stretch_amount: f64, turn: f64, efficiency: f64) -> Option<Drag> {
    if !drag.is_finite() {
        return None;
    }
    if drag <= 1.0 {
        // Catches up in one frame: nothing trails, but it may turn and stretch by its speed.
        return by_speed(stretch_amount, turn, efficiency);
    }
    let frame_ms = 1000.0 / FPS;
    let follow_ms = -frame_ms / (1.0 - 1.0 / drag).ln();
    let follow_ms = follow_ms
        .round()
        .clamp(f64::from(*DRAG_MS.start()), f64::from(*DRAG_MS.end()));
    let stretch = stretch_amount * efficiency / drag;
    let stretch = if stretch.is_finite() {
        stretch.clamp(0.0, f64::from(MAX_DRAG_STRETCH))
    } else {
        0.0
    };
    let turn = turn * efficiency * 100.0 / drag;
    let limit = f64::from(MAX_DRAG_TURN);
    let turn = if turn.is_finite() {
        turn.clamp(-limit, limit)
    } else {
        0.0
    };
    Some(Drag {
        follow_ms: follow_ms as u32,
        stretch: ((stretch * 1000.0).round() / 1000.0) as f32,
        turn: ((turn * 100.0).round() / 100.0) as f32,
        spring: 0.0,
        stay: false,
        turn_min: None,
        turn_max: None,
        ignore_jump: false,
    })
}

/// A sprite that turns and stretches by its own speed, as a part that stays.
fn by_speed(stretch_amount: f64, turn: f64, efficiency: f64) -> Option<Drag> {
    let per_frame = 1000.0 / FPS / EASE_MS;
    let stretch = stretch_amount * efficiency * per_frame;
    let stretch = if stretch.is_finite() {
        stretch.clamp(0.0, f64::from(MAX_DRAG_STRETCH))
    } else {
        0.0
    };
    let turn = turn * efficiency * 100.0 * per_frame;
    let limit = f64::from(MAX_DRAG_TURN);
    let turn = if turn.is_finite() {
        turn.clamp(-limit, limit)
    } else {
        0.0
    };
    let stretch = ((stretch * 1000.0).round() / 1000.0) as f32;
    let turn = ((turn * 100.0).round() / 100.0) as f32;
    (stretch != 0.0 || turn != 0.0).then_some(Drag {
        follow_ms: EASE_MS as u32,
        stretch,
        turn,
        spring: 0.0,
        stay: true,
        turn_min: None,
        turn_max: None,
        ignore_jump: false,
    })
}

/// The drag with the turn kept between `least` and `most` degrees, as PNGTuber Plus keeps it
/// (`rLimitMin`, `rLimitMax`; −180 and 180 when unset). Limits past FluxTuber's own cap are
/// left out, and limits the wrong way round are ignored.
pub(crate) fn with_limits(drag: Option<Drag>, least: f64, most: f64) -> Option<Drag> {
    let mut drag = drag?;
    let cap = f64::from(MAX_DRAG_TURN_DEG);
    if !(least.is_finite() && most.is_finite()) || least > most || drag.turn == 0.0 {
        return Some(drag);
    }
    let round = |d: f64| ((d * 100.0).round() / 100.0) as f32;
    drag.turn_min = (least > -cap).then(|| round(least.min(cap)));
    drag.turn_max = (most < cap).then(|| round(most.max(-cap)));
    Some(drag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_that_catches_up_at_once_does_not_trail() {
        assert_eq!(of(0.0, 0.0, 0.0, 1.0), None);
        assert_eq!(of(1.0, 0.0, 0.0, 1.0), None);
        assert_eq!(of(f64::NAN, 5.0, 0.0, 1.0), None);
    }

    #[test]
    fn a_sprite_that_does_not_trail_still_turns_and_stretches_by_its_speed() {
        // 16 degrees for each pixel it moved in a frame: a part that stays behind by a speed
        // times 103 ms turns as much.
        let d = of(0.0, 6.0, 16.0, 1.0).expect("turns");
        assert!(d.stay);
        assert_eq!(d.follow_ms, 103);
        assert_eq!(d.turn, 258.9);
        assert_eq!(d.stretch, 0.971);
        // Moving 3 pixels a frame (0.18 a millisecond) for a while: 18.5 pixels behind, which
        // turns it as far as 16 degrees times 3 pixels, held to the most a part turns.
        let lag = 0.18 * 103.0;
        assert!(
            (d.turn_at((0.0, lag)) - 48.0).abs() < 0.5,
            "{}",
            d.turn_at((0.0, lag))
        );
        assert_eq!(d.shift((3.0, 4.0)), (0.0, 0.0), "it stays where it belongs");
        assert_eq!(
            of(1.0, -4.0, 0.0, 1.0),
            None,
            "a shrinking stretch is not carried over"
        );
    }

    #[test]
    fn the_share_per_frame_becomes_milliseconds() {
        // A tenth of the gap per frame: about 158 ms to close two thirds of it.
        let d = of(10.0, 0.0, 0.0, 1.0).expect("trails");
        assert_eq!(d.follow_ms, 158);
        assert_eq!(d.stretch, 0.0);
        // Halfway each frame: 24 ms.
        assert_eq!(of(2.0, 0.0, 0.0, 1.0).expect("trails").follow_ms, 24);
        // Very slow ones are held to the longest FluxTuber allows.
        assert_eq!(
            of(1e6, 0.0, 0.0, 1.0).expect("trails").follow_ms,
            *DRAG_MS.end()
        );
    }

    #[test]
    fn the_stretch_is_counted_per_lag_and_kept_in_range() {
        assert_eq!(of(4.0, 2.0, 0.0, 1.0).expect("trails").stretch, 0.5);
        assert_eq!(of(4.0, 2.0, 0.0, 0.125).expect("trails").stretch, 0.063);
        assert_eq!(
            of(2.0, 1e9, 0.0, 1.0).expect("trails").stretch,
            MAX_DRAG_STRETCH
        );
        assert_eq!(of(2.0, -3.0, 0.0, 1.0).expect("trails").stretch, 0.0);
    }

    #[test]
    fn the_turn_is_counted_per_lag_and_kept_in_range() {
        assert_eq!(of(4.0, 0.0, 2.0, 1.0).expect("trails").turn, 50.0);
        assert_eq!(of(4.0, 0.0, -2.0, 0.125).expect("trails").turn, -6.25);
        assert_eq!(of(2.0, 0.0, 1e9, 1.0).expect("trails").turn, MAX_DRAG_TURN);
        assert_eq!(of(2.0, 0.0, f64::NAN, 1.0).expect("trails").turn, 0.0);
    }
}
