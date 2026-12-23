//! RahiTuber's idle motion ("breathing"). With `breathing` on, a layer goes through one breath
//! every `breathTime` seconds: it rises from rest to full and back, growing by `breathScaleX/Y`
//! and moving by `breathMoveX` and `breathHeight` pixels at the top. FluxTuber breathes about the
//! middle instead of from rest, so the size becomes a breath of half the growth and the move a
//! sway of half the distance, both once per breath. Turning with the breath is not carried over.

use fluxtuber_format::manifest::{BREATH_MS, MAX_BREATHE};
use fluxtuber_format::{Breathe, Wobble};
use roxmltree::Node;

use super::{flag, number};

/// RahiTuber's defaults for a breathing layer.
const BREATH_S: f64 = 4.0;
const BREATH_SCALE: f64 = 0.1;
const BREATH_HEIGHT_PX: f64 = 30.0;

/// The breath and the sway of a layer that breathes.
pub(super) fn of(layer: Node) -> (Option<Breathe>, Option<Wobble>) {
    if !flag(layer, "breathing", false) {
        return (None, None);
    }
    let seconds = number(layer, "breathTime", BREATH_S);
    if seconds <= 0.0 {
        return (None, None);
    }
    let period_ms = ((seconds * 1000.0).round() as u32).clamp(*BREATH_MS.start(), *BREATH_MS.end());
    let growth = (number(layer, "breathScaleX", BREATH_SCALE)
        + number(layer, "breathScaleY", BREATH_SCALE))
        / 2.0;
    let amount = ((growth / 2.0).abs().min(f64::from(MAX_BREATHE)) * 1000.0).round() / 1000.0;
    let breathe = (amount > 0.0).then_some(Breathe {
        amount: amount as f32,
        period_ms,
    });
    let freq = 1000.0 / f64::from(period_ms);
    let half = |v: f64| ((v.abs() / 2.0) * 100.0).round() / 100.0;
    let (x_amp, y_amp) = (
        half(number(layer, "breathMoveX", 0.0)),
        half(number(layer, "breathHeight", BREATH_HEIGHT_PX)),
    );
    let wobble = (x_amp > 0.0 || y_amp > 0.0).then_some(Wobble {
        x_amp: x_amp as f32,
        x_freq: freq as f32,
        y_amp: y_amp as f32,
        y_freq: freq as f32,
    });
    (breathe, wobble)
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    fn breath(xml: &str) -> (Option<Breathe>, Option<Wobble>) {
        let doc = Document::parse(xml).expect("test xml");
        of(doc.root_element())
    }

    #[test]
    fn a_breathing_layer_grows_and_moves_once_a_breath() {
        let (breathe, wobble) = breath(
            r#"<layer breathing="1" breathTime="2" breathScaleX="0.2" breathScaleY="0.2" breathHeight="10" breathMoveX="0"/>"#,
        );
        assert_eq!(
            breathe,
            Some(Breathe {
                amount: 0.1,
                period_ms: 2000
            })
        );
        let wobble = wobble.expect("a sway");
        assert_eq!((wobble.x_amp, wobble.y_amp, wobble.y_freq), (0.0, 5.0, 0.5));
    }

    #[test]
    fn defaults_and_off() {
        let (breathe, wobble) = breath(r#"<layer breathing="true"/>"#);
        assert_eq!(
            breathe,
            Some(Breathe {
                amount: 0.05,
                period_ms: 4000
            })
        );
        assert_eq!(wobble.map(|w| w.y_amp), Some(15.0));
        assert_eq!(
            breath(r#"<layer breathing="0" breathTime="2"/>"#),
            (None, None)
        );
        assert_eq!(
            breath(r#"<layer breathing="1" breathTime="0"/>"#),
            (None, None)
        );
    }
}
