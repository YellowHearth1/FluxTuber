//! How a Remix sprite is coloured: `tint` multiplies its own picture, `colored` multiplies the
//! sprite and everything under it (its alpha makes them see-through), and `blend_mode` mixes it
//! with what lies below.

use fluxtuber_format::Blend;

use crate::godot::Variant;

/// Red, green, blue and alpha, each 0 to 1.
pub(super) type Rgba = [f64; 4];

/// White and fully opaque: changes nothing.
pub(super) const PLAIN: Rgba = [1.0; 4];

/// The colour a sprite's state keeps under `key`, or plain white when there is none.
pub(super) fn color(st: &Variant, key: &str) -> Rgba {
    match st.get(key) {
        Some(Variant::Color(c)) => c.map(|v| f64::from(v).clamp(0.0, 1.0)),
        _ => PLAIN,
    }
}

/// Two colours laid over each other: each channel multiplied.
pub(super) fn mix(a: Rgba, b: Rgba) -> Rgba {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}

/// The part's tint (`#rrggbb`, none for white) and opacity for colour `c`.
pub(super) fn tint_and_opacity(c: Rgba) -> (Option<String>, f32) {
    let byte = |v: f64| (v * 255.0).round() as u8;
    let rgb = [byte(c[0]), byte(c[1]), byte(c[2])];
    let tint =
        (rgb != [255, 255, 255]).then(|| format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]));
    let opacity = ((c[3] * 100.0).round() / 100.0) as f32;
    (tint, opacity)
}

/// FluxTuber's blend mode for Remix's, and whether it had to be drawn normally instead.
pub(super) fn blend(st: &Variant) -> (Blend, bool) {
    match st
        .get("blend_mode")
        .and_then(Variant::as_str)
        .unwrap_or("Normal")
    {
        "Normal" => (Blend::Normal, false),
        "Add" => (Blend::Add, false),
        "Multiply" => (Blend::Multiply, false),
        _ => (Blend::Normal, true),
    }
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
    fn colours_multiply_and_white_is_no_tint() {
        let st = state(&[
            ("tint", Variant::Color([1.0, 0.5, 0.0, 1.0])),
            ("colored", Variant::Color([0.5, 1.0, 1.0, 0.5])),
        ]);
        let inherited = mix(PLAIN, color(&st, "colored"));
        let own = mix(inherited, color(&st, "tint"));
        assert_eq!(tint_and_opacity(own), (Some("#808000".into()), 0.5));
        assert_eq!(tint_and_opacity(color(&state(&[]), "tint")), (None, 1.0));
    }

    #[test]
    fn blends_fluxtuber_cannot_draw_are_drawn_normally() {
        let mode = |m: &str| blend(&state(&[("blend_mode", Variant::String(m.into()))]));
        assert_eq!(mode("Add"), (Blend::Add, false));
        assert_eq!(mode("Multiply"), (Blend::Multiply, false));
        assert_eq!(mode("Burn"), (Blend::Normal, true));
        assert_eq!(blend(&state(&[])), (Blend::Normal, false));
    }
}
