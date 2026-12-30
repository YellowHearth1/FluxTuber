//! How a RahiTuber layer is drawn over the ones below (`blendMode`), whether it keeps
//! turning (`constantRotation`, degrees a second) and how it shakes while screaming
//! (`screamVibrate`, `screamVibrateAmount` pixels, `screamVibrateSpeed`).
//!
//! RahiTuber's modes are names such as `bm.b04Multiply`; older files leave out the `bm.bNN`
//! prefix. Normal, Add and Multiply have the same meaning in FluxTuber; Lighten, Darken,
//! Subtract, Overwrite, Erase, Clip and the rest have none and are drawn normally.

use fluxtuber_format::manifest::MAX_SPIN;
use fluxtuber_format::{Blend, Scream, Spin};
use roxmltree::Node;

/// The layer's blend mode, and whether it had one FluxTuber can not draw.
pub(super) fn blend(layer: Node) -> (Blend, bool) {
    let Some(name) = layer.attribute("blendMode").map(str::trim) else {
        return (Blend::Normal, false);
    };
    let bare = name
        .rsplit_once(|c: char| c.is_ascii_digit())
        .map_or(name, |(_, b)| b);
    let bare = bare.trim_start_matches("bm.b");
    match bare.to_ascii_lowercase().as_str() {
        "" | "normal" => (Blend::Normal, false),
        "add" => (Blend::Add, false),
        "multiply" => (Blend::Multiply, false),
        _ => (Blend::Normal, true),
    }
}

/// The layer's steady turning, if it turns.
pub(super) fn spin(layer: Node) -> Option<Spin> {
    let deg = layer
        .attribute("constantRotation")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && v.abs() >= 0.01)?;
    Some(Spin {
        deg_per_s: deg.clamp(-MAX_SPIN, MAX_SPIN),
    })
}

/// The avatar's screaming from the first layer with a scream picture: RahiTuber shakes such a
/// layer `screamVibrateAmount` pixels each way (5 unless set) while it screams, unless
/// `screamVibrate` is off or its speed is 0.
pub(super) fn scream(layer: Node) -> Scream {
    let usual = super::defaults::SCREAM;
    let num = |key: &str, default: f32| {
        layer
            .attribute(key)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    };
    let on = !matches!(
        layer.attribute("screamVibrate").map(str::trim),
        Some("false" | "0")
    );
    let shakes = on && num("screamVibrateSpeed", 1.0) > 0.0;
    Scream {
        level: usual.level,
        shake_px: if shakes {
            num("screamVibrateAmount", 5.0).clamp(0.0, 200.0)
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(attrs: &str) -> String {
        format!("<layer {attrs}/>")
    }

    #[test]
    fn blend_modes_and_turning_come_along() {
        let cases = [
            ("", Blend::Normal, false),
            ("blendMode=\"bm.b00Normal\"", Blend::Normal, false),
            ("blendMode=\"bm.b03Add\"", Blend::Add, false),
            ("blendMode=\"bm.b04Multiply\"", Blend::Multiply, false),
            ("blendMode=\"Multiply\"", Blend::Multiply, false),
            ("blendMode=\"bm.b02Darken\"", Blend::Normal, true),
        ];
        for (attrs, want, ignored) in cases {
            let xml = layer(attrs);
            let doc = roxmltree::Document::parse(&xml).expect("xml");
            assert_eq!(blend(doc.root_element()), (want, ignored), "{attrs}");
        }
        let xml = layer("constantRotation=\"-45\"");
        let doc = roxmltree::Document::parse(&xml).expect("xml");
        assert_eq!(spin(doc.root_element()).map(|s| s.deg_per_s), Some(-45.0));
        let xml = layer("constantRotation=\"0\"");
        let doc = roxmltree::Document::parse(&xml).expect("xml");
        assert!(spin(doc.root_element()).is_none());
    }

    #[test]
    fn a_screaming_layer_shakes_as_far_as_it_says() {
        let shake = |attrs: &str| {
            let xml = layer(attrs);
            let doc = roxmltree::Document::parse(&xml).expect("xml");
            scream(doc.root_element()).shake_px
        };
        assert_eq!(shake(""), 5.0);
        assert_eq!(shake("screamVibrateAmount=\"12\""), 12.0);
        assert_eq!(
            shake("screamVibrate=\"false\" screamVibrateAmount=\"12\""),
            0.0
        );
        assert_eq!(shake("screamVibrateSpeed=\"0\""), 0.0);
    }
}
