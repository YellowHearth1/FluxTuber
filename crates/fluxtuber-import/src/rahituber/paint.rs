//! How a RahiTuber layer is drawn over the ones below (`blendMode`) and whether it keeps
//! turning (`constantRotation`, degrees a second).
//!
//! RahiTuber's modes are names such as `bm.b04Multiply`; older files leave out the `bm.bNN`
//! prefix. Normal, Add and Multiply have the same meaning in FluxTuber; Lighten, Darken,
//! Subtract, Overwrite, Erase, Clip and the rest have none and are drawn normally.

use fluxtuber_format::manifest::MAX_SPIN;
use fluxtuber_format::{Blend, Spin};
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
}
