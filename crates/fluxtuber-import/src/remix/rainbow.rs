//! Remix rainbow sprites: the picture, and unless `rainbow_self` its children, go round the hues.

use crate::godot::Variant;

/// A sprite's rainbow: how long one round of the colours takes, and whether its children go
/// round too (Remix's `rainbow_self` keeps it to the sprite). Remix turns the hue by
/// `rainbow_speed` of a round each second.
pub(super) fn of(st: &Variant) -> (Option<u32>, bool) {
    let on = st
        .get("rainbow")
        .and_then(Variant::as_bool)
        .unwrap_or(false);
    let speed = st
        .get("rainbow_speed")
        .and_then(Variant::as_f64)
        .unwrap_or(0.01);
    if !on || speed.is_nan() || speed <= 0.0 {
        return (None, false);
    }
    let range = fluxtuber_format::manifest::RAINBOW_MS;
    let ms = (1000.0 / speed).clamp(f64::from(*range.start()), f64::from(*range.end()));
    let own = st
        .get("rainbow_self")
        .and_then(Variant::as_bool)
        .unwrap_or(false);
    (Some(ms.round() as u32), !own)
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
    fn a_rainbow_takes_its_speed_and_passes_on_unless_kept_to_itself() {
        let on = |speed: f64, own: bool| {
            of(&state(&[
                ("rainbow", Variant::Bool(true)),
                ("rainbow_speed", Variant::Float(speed)),
                ("rainbow_self", Variant::Bool(own)),
            ]))
        };
        assert_eq!(on(0.25, false), (Some(4000), true));
        assert_eq!(on(0.25, true), (Some(4000), false));
        assert_eq!(on(0.001, false).0, Some(120_000), "slowest round");
        assert_eq!(on(0.0, false), (None, false));
        assert_eq!(
            of(&state(&[("rainbow_speed", Variant::Float(1.0))])),
            (None, false)
        );
    }
}
