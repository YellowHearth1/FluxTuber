//! Trailing parts from PNGTuber Plus and PNGTuber Remix. Both move a sprite a share of the way
//! to where it should be on every drawn frame: `1 / drag` of the gap, at their usual 60 frames a
//! second. FluxTuber's [`Drag`] counts the same catching up in milliseconds. Both also stretch
//! a sprite by how fast it trails (`stretchAmount`) and turn it by that speed (`rotDrag` in
//! Plus, `rdragStr` degrees in Remix); FluxTuber stretches and turns by how far behind a part
//! is, which for a part catching up like this comes to `stretchAmount / drag` per 100 pixels and
//! `100 · rotDrag / drag` degrees per 100 pixels, times the efficiency Remix multiplies both by.
//! Plus is taken to turn as Remix does at full efficiency.

use fluxtuber_format::manifest::{DRAG_MS, Drag, MAX_DRAG_STRETCH, MAX_DRAG_TURN};

/// Frames a second both programs count their catching up in.
const FPS: f64 = 60.0;

/// The [`Drag`] of a sprite with this `drag`, `stretchAmount` and turning by the trail (in
/// degrees), or `None` when it does not trail. `efficiency` is 1 for Plus and Remix's
/// `phys_eff / 200` for Remix.
pub(crate) fn of(drag: f64, stretch_amount: f64, turn: f64, efficiency: f64) -> Option<Drag> {
    if !drag.is_finite() || drag <= 1.0 {
        return None; // Catches up in one frame: nothing trails.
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_that_catches_up_at_once_does_not_trail() {
        assert_eq!(of(0.0, 5.0, 0.0, 1.0), None);
        assert_eq!(of(1.0, 5.0, 0.0, 1.0), None);
        assert_eq!(of(f64::NAN, 5.0, 0.0, 1.0), None);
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
