//! Remix sprites that trail behind, stretch and turn (`dragSpeed`, `stretchAmount`, `rdragStr`),
//! as a FluxTuber `drag`; see [`crate::drag`]. Remix weakens the stretch by the sprite's `phys_eff` out of 200.

use fluxtuber_format::manifest::Drag;

use crate::godot::Variant;

/// `phys_eff` of a sprite that does not set it.
const DEFAULT_EFFICIENCY: f64 = 25.0;

/// The trailing of a sprite's state, if it trails.
pub(super) fn of(st: &Variant) -> Option<Drag> {
    let num = |key: &str| st.get(key).and_then(Variant::as_f64);
    crate::drag::of(
        num("dragSpeed").unwrap_or(0.0),
        num("stretchAmount").unwrap_or(0.0),
        num("rdragStr").unwrap_or(0.0),
        num("phys_eff").unwrap_or(DEFAULT_EFFICIENCY) / 200.0,
    )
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
