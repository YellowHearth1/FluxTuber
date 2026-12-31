//! Remix sprites with the wiggle shader on (`wiggle`), as a part whose picture leans
//! (`twist`).
//!
//! Remix turns each row of the picture round `wiggle_rot_offset` (a share of its width and
//! height, the middle unless set) by `sin(tick × wiggle_freq) × wiggle_amp` radians at the top
//! row, less going down and none at the bottom row. Remix eases the turn a little each frame,
//! which FluxTuber leaves out; it also leaves out `wiggle_physics`, which shifts the swing by how
//! far the sprite's parent has moved.

use fluxtuber_format::manifest::{MAX_TWIST_DEG, TWIST_MS, Twist};

use crate::godot::Variant;

/// The lean of a sprite's state, if its wiggle is on and moves. `ticks_per_second` is how fast
/// Remix's clock runs: once a second when it counts time, else once a frame.
pub(super) fn of(st: &Variant, ticks_per_second: f64) -> Option<Twist> {
    let on = st.get("wiggle").and_then(Variant::as_bool).unwrap_or(false);
    let num = |key: &str| st.get(key).and_then(Variant::as_f64).unwrap_or(0.0);
    let (amp, freq) = (
        num("wiggle_amp"),
        num("wiggle_freq").abs() * ticks_per_second,
    );
    if !on || amp == 0.0 || freq == 0.0 || !amp.is_finite() || !freq.is_finite() {
        return None;
    }
    let max = f64::from(MAX_TWIST_DEG);
    let period_ms = (std::f64::consts::TAU / freq * 1000.0)
        .round()
        .clamp(f64::from(*TWIST_MS.start()), f64::from(*TWIST_MS.end()));
    let (x, y) = st
        .get("wiggle_rot_offset")
        .and_then(Variant::as_vec2)
        .unwrap_or((0.5, 0.5));
    let share = |n: f64| {
        if n.is_finite() {
            n.clamp(0.0, 1.0) as f32
        } else {
            0.5
        }
    };
    let round = |n: f64| ((n * 100.0).round() / 100.0) as f32;
    Some(Twist {
        deg: round(amp.to_degrees().clamp(-max, max)),
        period_ms: period_ms as u32,
        x: share(x),
        y: share(y),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(pairs: &[(&str, Variant)]) -> Variant {
        Variant::Dictionary(
            pairs
                .iter()
                .map(|(k, v)| (Variant::String((*k).into()), v.clone()))
                .collect(),
        )
    }

    #[test]
    fn a_wiggling_sprite_leans() {
        let st = state(&[
            ("wiggle", Variant::Bool(true)),
            ("wiggle_amp", Variant::Float(0.2)),
            ("wiggle_freq", Variant::Float(2.0)),
            ("wiggle_rot_offset", Variant::Vector2(0.5, 1.0)),
        ]);
        let t = of(&st, 1.0).expect("a lean");
        assert_eq!((t.deg, t.period_ms, t.x, t.y), (11.46, 3142, 0.5, 1.0));
        // Counted in frames, the same numbers swing 60 times as fast: faster than FluxTuber's
        // quickest swing, which is taken instead.
        assert_eq!(of(&st, 60.0).map(|t| t.period_ms), Some(100));
    }

    #[test]
    fn a_still_or_turned_off_wiggle_is_left_out() {
        let off = state(&[
            ("wiggle", Variant::Bool(false)),
            ("wiggle_amp", Variant::Float(0.2)),
            ("wiggle_freq", Variant::Float(2.0)),
        ]);
        assert_eq!(of(&off, 1.0), None);
        let still = state(&[
            ("wiggle", Variant::Bool(true)),
            ("wiggle_freq", Variant::Float(2.0)),
        ]);
        assert_eq!(of(&still, 1.0), None);
    }
}
