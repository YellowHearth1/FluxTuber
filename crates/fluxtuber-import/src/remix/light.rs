//! The light of a Remix avatar (`settings_dict.light_states`, one per state) and the sprites'
//! normal maps (`normal_id`), as FluxTuber's `effects.light`, an expression's `light` and a
//! part's `normal_map`.
//!
//! Written from what Remix files keep and how Godot draws a 2D point light; no Remix code is
//! used. Remix's light is a Godot point light with a round fading picture 64 pixels wide, drawn
//! 12 times larger and then by the state's `scale`: full out to 0.168 of the way to the
//! picture's corner and gone at 0.685 of it. So it reaches `0.685 × 32 × √2 × 12 × scale`
//! pixels, about 372 at a scale of 1, and is full out to about a quarter of that. `blend` 0
//! adds the light, 1 takes it away and 2 paints it over. A state whose light is off has none.

use fluxtuber_format::manifest::{MAX_LIGHT_ENERGY, MAX_LIGHT_RADIUS};
use fluxtuber_format::{Light, LightBlend};

use crate::godot::Variant;

/// How far Remix's light reaches at a scale of 1, in its pixels.
const REACH_AT_SCALE_1: f64 = 0.685 * 32.0 * std::f64::consts::SQRT_2 * 12.0;

/// Each state's light, in Remix's own coordinates (the same as its top-level sprites'):
/// `None` where the state's light is off or missing.
pub(super) fn per_state(root: &Variant) -> Vec<Option<Light>> {
    let Some(Variant::Array(states)) = root
        .get("settings_dict")
        .and_then(|s| s.get("light_states"))
    else {
        return Vec::new();
    };
    states.iter().map(of).collect()
}

fn of(state: &Variant) -> Option<Light> {
    if !state
        .get("visible")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let (x, y) = state.get("global_position").and_then(Variant::as_vec2)?;
    let scale = state
        .get("scale")
        .and_then(Variant::as_vec2)
        .map_or(1.0, |(sx, sy)| (sx.abs() + sy.abs()) / 2.0);
    let energy = state.get("energy").and_then(Variant::as_f64).unwrap_or(2.0);
    let color = match state.get("color") {
        Some(Variant::Color(c)) => *c,
        _ => [1.0; 4],
    };
    // Godot weighs the light by its colour's alpha, so it is folded into the strength.
    let strength = energy * f64::from(color[3].clamp(0.0, 1.0));
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let blend = match state.get("blend").and_then(Variant::as_i64) {
        Some(1) => LightBlend::Subtract,
        Some(2) => LightBlend::Mix,
        _ => LightBlend::Add,
    };
    let round = |v: f64| ((v * 100.0).round() / 100.0) as f32;
    let spot = f64::from(MAX_LIGHT_RADIUS);
    let light = Light {
        x: round(x.clamp(-spot, spot)),
        y: round(y.clamp(-spot, spot)),
        radius_px: round((REACH_AT_SCALE_1 * scale).clamp(1.0, spot)),
        color: format!(
            "#{:02x}{:02x}{:02x}",
            byte(color[0]),
            byte(color[1]),
            byte(color[2])
        ),
        energy: round(strength.clamp(0.0, f64::from(MAX_LIGHT_ENERGY))),
        blend,
    };
    (x.is_finite() && y.is_finite() && light.energy > 0.0).then_some(light)
}

/// The light moved by `(dx, dy)`, as the importer moves the sprites onto the canvas.
pub(super) fn moved(light: &Light, dx: f32, dy: f32) -> Light {
    let spot = MAX_LIGHT_RADIUS;
    Light {
        x: (light.x + dx).clamp(-spot, spot),
        y: (light.y + dy).clamp(-spot, spot),
        ..light.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(pairs: Vec<(&str, Variant)>) -> Variant {
        Variant::Dictionary(
            pairs
                .into_iter()
                .map(|(k, v)| (Variant::String(k.into()), v))
                .collect(),
        )
    }

    #[test]
    fn each_state_keeps_its_own_light() {
        let root = dict(vec![(
            "settings_dict",
            dict(vec![(
                "light_states",
                Variant::Array(vec![
                    dict(vec![
                        ("visible", Variant::Bool(true)),
                        ("energy", Variant::Float(2.0)),
                        ("color", Variant::Color([1.0, 0.5, 0.0, 1.0])),
                        ("global_position", Variant::Vector2(-400.0, -80.0)),
                        ("scale", Variant::Vector2(2.0, 2.0)),
                        ("blend", Variant::Int(0)),
                    ]),
                    dict(vec![
                        ("visible", Variant::Bool(true)),
                        ("energy", Variant::Float(1.0)),
                        ("global_position", Variant::Vector2(10.0, 20.0)),
                        ("blend", Variant::Int(1)),
                    ]),
                    dict(vec![("visible", Variant::Bool(false))]),
                ]),
            )]),
        )]);
        let lights = per_state(&root);
        assert_eq!(lights.len(), 3);
        let first = lights[0].clone().expect("a light");
        assert_eq!((first.x, first.y, first.energy), (-400.0, -80.0, 2.0));
        assert_eq!(first.color, "#ff8000");
        assert!(
            (first.radius_px - 743.99).abs() < 0.01,
            "{}",
            first.radius_px
        );
        assert_eq!(first.blend, LightBlend::Add);
        let second = lights[1].clone().expect("a light");
        assert_eq!(
            (second.blend, second.color.as_str()),
            (LightBlend::Subtract, "#ffffff")
        );
        assert_eq!(lights[2], None, "turned off");
        assert!(first.is_valid() && second.is_valid());
        let on_canvas = moved(&first, 500.0, 100.0);
        assert_eq!((on_canvas.x, on_canvas.y), (100.0, 20.0));
    }
}
