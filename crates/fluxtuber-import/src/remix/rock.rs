//! Remix sprites that rock about their pivot on their own (`rot_frq`, `rot_degree`), as a part
//! that rocks (`rock`).
//!
//! Remix adds `sin(tick × rot_frq) × rot_degree` degrees to the sprite's turn, held inside
//! `rLimitMin` and `rLimitMax` together with the drag turn, and eases the result a little each
//! frame, which FluxTuber leaves out. Saves from before Remix had `rot_degree` kept a true or
//! false there; Remix then reads `rdragStr` in its place, and so does this.

use fluxtuber_format::Rock;
use fluxtuber_format::manifest::{MAX_ROCK_DEG, ROCK_MS};

use crate::godot::Variant;

/// The rock of a sprite's state, if it rocks. `ticks_per_second` is how fast Remix's clock
/// runs: once a second when it counts time, else once a frame.
pub(super) fn of(st: &Variant, ticks_per_second: f64) -> Option<Rock> {
    let num = |key: &str| st.get(key).and_then(Variant::as_f64);
    let degree = match st.get("rot_degree") {
        Some(Variant::Bool(_)) => num("rdragStr"),
        _ => num("rot_degree"),
    }
    .unwrap_or(0.0);
    let freq = num("rot_frq").unwrap_or(0.0).abs() * ticks_per_second;
    if degree == 0.0 || freq == 0.0 || !freq.is_finite() {
        return None;
    }
    // The limits hold the rock too, so it reaches no further than the nearer of them.
    let limit = [num("rLimitMin"), num("rLimitMax")]
        .into_iter()
        .flatten()
        .map(f64::abs)
        .fold(f64::from(MAX_ROCK_DEG), f64::min);
    if limit == 0.0 {
        return None;
    }
    let period_ms = (std::f64::consts::TAU / freq * 1000.0)
        .round()
        .clamp(f64::from(*ROCK_MS.start()), f64::from(*ROCK_MS.end()));
    Some(Rock {
        deg: ((degree.clamp(-limit, limit) * 100.0).round() / 100.0) as f32,
        period_ms: period_ms as u32,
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
    fn a_rocking_sprite_rocks_as_far_and_as_fast() {
        let rocking = |degree: f64, freq: f64| {
            of(
                &state(&[
                    ("rot_degree", Variant::Float(degree)),
                    ("rot_frq", Variant::Float(freq)),
                ]),
                1.0,
            )
        };
        // sin(t × π) goes there and back in two seconds.
        assert_eq!(
            rocking(15.0, std::f64::consts::PI),
            Some(Rock {
                deg: 15.0,
                period_ms: 2_000
            })
        );
        assert_eq!(rocking(-15.0, 1.0).map(|r| r.deg), Some(-15.0));
        assert_eq!(rocking(400.0, 1.0).map(|r| r.deg), Some(MAX_ROCK_DEG));
        assert_eq!(rocking(0.0, 1.0), None);
        assert_eq!(rocking(10.0, 0.0), None);
    }

    #[test]
    fn limits_and_older_saves() {
        let held = of(
            &state(&[
                ("rot_degree", Variant::Float(40.0)),
                ("rot_frq", Variant::Float(0.05)),
                ("rLimitMin", Variant::Int(-25)),
                ("rLimitMax", Variant::Int(60)),
            ]),
            60.0,
        )
        .expect("rocks");
        assert_eq!(held.deg, 25.0, "the nearer limit");
        assert_eq!(
            held.period_ms, 2_094,
            "a clock that counts frames at 60 a second"
        );
        let older = of(
            &state(&[
                ("rot_degree", Variant::Bool(true)),
                ("rdragStr", Variant::Float(12.0)),
                ("rot_frq", Variant::Float(1.0)),
            ]),
            1.0,
        );
        assert_eq!(older.map(|r| r.deg), Some(12.0));
    }
}
