//! RahiTuber layers that move with another layer (`motionParent`) a moment later
//! (`motionDelayTime` seconds, or `motionDelay` frames in older saves) and with a soft follow
//! (`motionDrag`, the share of each frame's step it holds back). FluxTuber moves every layer
//! with the whole avatar, so such a layer becomes a part that trails behind (`drag`): it
//! catches up over the delay plus the soft follow, and swings like a spring when the layer has
//! one (`motionSpring`, 0 to just under 1). Copying the other layer's own turning and size is
//! not carried over, and that is still reported.

use fluxtuber_format::manifest::{DRAG_MS, Drag, MAX_DRAG_SPRING, MAX_DRAG_STRETCH};
use roxmltree::Node;

use super::number;

/// Frames a second RahiTuber counts `motionDelay` and `motionDrag` in.
const FPS: f64 = 60.0;

/// How fast a layer with only a spring catches up, in milliseconds.
const SPRING_ONLY_MS: u32 = 150;

/// How much longer a trailing layer grows per 100 pixels behind (`Drag::stretch`), when it
/// stretches with its motion (`motionStretch` 1 or 2). RahiTuber stretches it by
/// `stretchStrength` times how far behind it is over its size along the stretch, so per 100
/// pixels that is the strength times 100 over the picture's longer side. `size` is the idle
/// picture's frame.
pub(super) fn stretch(layer: Node, size: (f64, f64)) -> f32 {
    let mode = number(layer, "motionStretch", 0.0) as i64;
    if !(1..=2).contains(&mode) {
        return 0.0;
    }
    let (w, h) = size;
    let (strength, side) = if h >= w {
        (number(layer, "stretchStrengthY", 1.0), h)
    } else {
        (number(layer, "stretchStrengthX", 1.0), w)
    };
    if side <= 0.0 {
        return 0.0;
    }
    let per_100 = (strength.abs() * 100.0 / side).clamp(0.0, f64::from(MAX_DRAG_STRETCH));
    ((per_100 * 100.0).round() / 100.0) as f32
}

/// Whether the layer follows another layer's motion at all.
pub(super) fn linked(layer: Node) -> bool {
    layer
        .attribute("motionParent")
        .is_some_and(|p| !p.is_empty() && p != "-1")
}

/// The trailing of a layer that follows another layer late or softly, if it does.
pub(super) fn of(layer: Node) -> Option<Drag> {
    if !linked(layer) {
        return None;
    }
    let delay_s = match layer.attribute("motionDelayTime") {
        Some(_) => number(layer, "motionDelayTime", 0.0),
        None => number(layer, "motionDelay", 0.0) / FPS,
    }
    .max(0.0);
    let held = number(layer, "motionDrag", 0.0).clamp(0.0, 0.999);
    // Holding back `held` of every step closes `1 - held` of the gap a frame.
    let soft_ms = crate::drag::of(1.0 / (1.0 - held), 0.0, 0.0, 1.0).map_or(0, |d| d.follow_ms);
    let spring = number(layer, "motionSpring", 0.0).clamp(0.0, f64::from(MAX_DRAG_SPRING)) as f32;
    let mut follow_ms = (delay_s * 1000.0).round() as u32 + soft_ms;
    if spring > 0.0 {
        // A spring with no delay or soft follow of its own still needs a pace to swing at.
        follow_ms = follow_ms.max(SPRING_ONLY_MS);
    }
    if follow_ms < *DRAG_MS.start() {
        return None;
    }
    Some(Drag {
        follow_ms: follow_ms.min(*DRAG_MS.end()),
        stretch: 0.0,
        turn: 0.0,
        spring,
        stay: false,
        turn_min: None,
        turn_max: None,
        ignore_jump: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;

    fn drag(xml: &str) -> Option<Drag> {
        let doc = Document::parse(xml).expect("test xml");
        of(doc.root_element())
    }

    #[test]
    fn a_follower_can_stretch_with_its_motion() {
        let at = |xml: &str, size| {
            let doc = Document::parse(xml).expect("test xml");
            stretch(doc.root_element(), size)
        };
        let hanging = r#"<layer motionStretch="1" stretchStrengthY="0.5"/>"#;
        assert_eq!(at(hanging, (40.0, 200.0)), 0.25, "0.5 × 100 over 200 tall");
        let wide = r#"<layer motionStretch="2" stretchStrengthX="2"/>"#;
        assert_eq!(at(wide, (100.0, 20.0)), 2.0);
        assert_eq!(
            at(r#"<layer stretchStrengthY="3"/>"#, (10.0, 10.0)),
            0.0,
            "off"
        );
    }

    #[test]
    fn a_late_or_soft_follower_trails_behind() {
        let late = drag(r#"<layer motionParent="abc" motionDelayTime="0.25"/>"#);
        assert_eq!(late.map(|d| d.follow_ms), Some(250));
        // An older save counts the delay in frames.
        let frames = drag(r#"<layer motionParent="abc" motionDelay="12"/>"#);
        assert_eq!(frames.map(|d| d.follow_ms), Some(200));
        // Holding back nine tenths a frame: about 158 ms.
        let soft = drag(r#"<layer motionParent="abc" motionDrag="0.9"/>"#);
        assert_eq!(soft.map(|d| d.follow_ms), Some(158));
        let both = drag(r#"<layer motionParent="abc" motionDelayTime="0.1" motionDrag="0.9"/>"#);
        assert_eq!(both.map(|d| d.follow_ms), Some(258));
    }

    #[test]
    fn a_spring_comes_along() {
        let springy = drag(r#"<layer motionParent="abc" motionSpring="0.5"/>"#).expect("trails");
        assert_eq!((springy.follow_ms, springy.spring), (SPRING_ONLY_MS, 0.5));
        let both =
            drag(r#"<layer motionParent="abc" motionDelayTime="0.3" motionSpring="0.999"/>"#)
                .expect("trails");
        assert_eq!((both.follow_ms, both.spring), (300, MAX_DRAG_SPRING));
        assert_eq!(
            drag(r#"<layer motionSpring="0.5"/>"#),
            None,
            "no link, no trail"
        );
    }

    #[test]
    fn no_link_or_no_lag_is_no_trail() {
        assert_eq!(drag(r#"<layer motionDelayTime="0.25"/>"#), None);
        assert_eq!(
            drag(r#"<layer motionParent="-1" motionDelayTime="0.25"/>"#),
            None
        );
        assert_eq!(drag(r#"<layer motionParent="abc"/>"#), None);
        assert_eq!(
            drag(r#"<layer motionParent="abc" motionDelayTime="99"/>"#).map(|d| d.follow_ms),
            Some(*DRAG_MS.end())
        );
    }
}
