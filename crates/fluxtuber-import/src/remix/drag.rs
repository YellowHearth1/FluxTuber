//! Remix sprites that trail behind, stretch and turn (`dragSpeed`, `stretchAmount`, `rdragStr`),
//! as a FluxTuber `drag`; see [`crate::drag`]. Remix weakens the stretch by the sprite's `phys_eff` out of 200,
//! keeps the turn between `rLimitMin` and `rLimitMax`, and with `ignore_bounce` lets the avatar's
//! bounce leave the drag alone.

use fluxtuber_format::manifest::Drag;

use crate::godot::Variant;

/// `phys_eff` of a sprite that does not set it.
const DEFAULT_EFFICIENCY: f64 = 25.0;

/// The trailing of a sprite's state, if it trails.
pub(super) fn of(st: &Variant) -> Option<Drag> {
    let num = |key: &str| st.get(key).and_then(Variant::as_f64);
    let drag = crate::drag::of(
        num("dragSpeed").unwrap_or(0.0),
        num("stretchAmount").unwrap_or(0.0),
        num("rdragStr").unwrap_or(0.0),
        num("phys_eff").unwrap_or(DEFAULT_EFFICIENCY) / 200.0,
    );
    // Remix keeps the turn between `rLimitMin` and `rLimitMax` degrees, as Plus does.
    let mut drag = crate::drag::with_limits(
        drag,
        num("rLimitMin").unwrap_or(-180.0),
        num("rLimitMax").unwrap_or(180.0),
    )?;
    // Remix's `ignore_bounce` takes the avatar's bounce out of what moves the sprite's drag
    // (unless the sprite is static, which moves nothing anyway).
    let flag = |key: &str| st.get(key).and_then(Variant::as_bool).unwrap_or(false);
    drag.ignore_jump = flag("ignore_bounce") && !flag("static_obj");
    Some(drag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(pairs: &[(&str, f64)]) -> Variant {
        Variant::Dictionary(
            pairs
                .iter()
                .map(|(k, v)| (Variant::String((*k).into()), Variant::Float(*v)))
                .collect(),
        )
    }

    #[test]
    fn turn_limits_come_along() {
        let d = of(&state(&[
            ("dragSpeed", 10.0),
            ("rdragStr", 4.0),
            ("rLimitMin", -30.0),
            ("rLimitMax", 180.0),
        ]))
        .expect("trails");
        assert_eq!((d.turn_min, d.turn_max), (Some(-30.0), None));
    }

    #[test]
    fn a_sprite_that_ignores_the_bounce_does_not_trail_after_it() {
        let mut st = state(&[("dragSpeed", 10.0)]);
        assert!(!of(&st).expect("trails").ignore_jump);
        if let Variant::Dictionary(pairs) = &mut st {
            pairs.push((Variant::String("ignore_bounce".into()), Variant::Bool(true)));
        }
        assert!(of(&st).expect("trails").ignore_jump);
    }

    #[test]
    fn a_trailing_sprite_keeps_its_speed_and_a_weakened_stretch() {
        let d = of(&state(&[("dragSpeed", 10.0), ("stretchAmount", 40.0)])).expect("trails");
        // 40 stretch at a quarter of Remix's full efficiency, over 10 frames of catching up.
        assert_eq!((d.follow_ms, d.stretch), (158, 0.5));
        let d = of(&state(&[
            ("dragSpeed", 10.0),
            ("stretchAmount", 40.0),
            ("phys_eff", 200.0),
        ]))
        .expect("trails");
        assert_eq!(d.stretch, 4.0);
        let by_speed = of(&state(&[("stretchAmount", 40.0)])).expect("stretches by its speed");
        assert!(by_speed.stay, "no trail, but it stretches as it moves");
        assert_eq!(of(&state(&[])), None, "nothing at all");
    }
}
