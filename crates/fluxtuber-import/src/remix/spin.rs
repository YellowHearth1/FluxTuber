//! Remix sprites that keep turning (`should_rotate`): Remix adds `should_rot_speed` radians to
//! the turn on every drawn frame, which at its usual 60 frames a second makes a steady spin. The
//! sprite's children turn with it, as they do with a FluxTuber spin.

use fluxtuber_format::Spin;
use fluxtuber_format::manifest::MAX_SPIN;

use crate::godot::Variant;

/// Frames a second Remix draws by default; the spin speed is counted per frame.
const REMIX_FPS: f64 = 60.0;

/// The spin of a sprite's state, if it turns.
pub(super) fn of(st: &Variant) -> Option<Spin> {
    if !st
        .get("should_rotate")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let per_frame = st
        .get("should_rot_speed")
        .and_then(Variant::as_f64)
        .unwrap_or(0.01);
    let deg_per_s = (per_frame * REMIX_FPS).to_degrees();
    if !deg_per_s.is_finite() || deg_per_s.abs() < 0.01 {
        return None;
    }
    let limit = f64::from(MAX_SPIN);
    Some(Spin {
        deg_per_s: ((deg_per_s.clamp(-limit, limit) * 100.0).round() / 100.0) as f32,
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
    fn a_turning_sprite_spins_at_sixty_steps_a_second() {
        let turning = |speed: f64| {
            of(&state(&[
                ("should_rotate", Variant::Bool(true)),
                ("should_rot_speed", Variant::Float(speed)),
            ]))
        };
        assert_eq!(turning(0.01).map(|s| s.deg_per_s), Some(34.38));
        assert_eq!(
            turning(-0.01).map(|s| s.deg_per_s),
            Some(-34.38),
            "the other way"
        );
        assert_eq!(turning(10.0).map(|s| s.deg_per_s), Some(MAX_SPIN));
        assert_eq!(turning(0.0), None);
        assert_eq!(
            of(&state(&[("should_rot_speed", Variant::Float(1.0))])),
            None
        );
    }
}
