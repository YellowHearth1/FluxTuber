//! A RahiTuber layer that follows the mouse or a gamepad (`trackingEnabled`, `trackingType`), as
//! a part's `look`. Read from RahiTuber's open source code; none of it is used.
//!
//! RahiTuber moves a following layer up to `trackingLimitX` / `trackingLimitY` pixels (50 each
//! unless set) and turns it up to `trackingRotLimitX` degrees as the mouse or the stick goes to
//! the side and `trackingRotLimitY` as it goes down; `followElliptical` keeps the point inside a
//! circle. The limits are the layer's own, or the file's `<GlobalTracking>` ones when
//! `useGlobalMotion` says so. Each frame it closes `1 / (1 + 10 × trackingSmooth)` of the way
//! (`trackingSmooth` 0.2 unless set). Older files say only `followMouse` and `mouseLimitX/Y`.
//!
//! What a look follows is one setting for the whole avatar in FluxTuber, so the mouse, a
//! gamepad's left stick, or both, all become a look. A layer that follows only the right stick
//! or the cross buttons stands still, with a warning.

use fluxtuber_format::{Look, MAX_LOOK_TURN};
use roxmltree::Node;

use super::{child, flag, number};

/// `trackingType`: 1 the mouse, 2 a gamepad, 3 both.
const MOUSE: i64 = 1;
const GAMEPAD: i64 = 2;
/// `trackingAxis`: 0 the left stick, 1 the right one, 2 the cross buttons.
const LEFT_STICK: i64 = 0;
/// `trackingScaleMode` from this one on counts from the bottom-left corner.
const SCALE_FROM_CORNER: i64 = 2;
/// RahiTuber draws about this many frames a second.
const FRAMES_PER_SECOND: f64 = 60.0;

/// How a layer follows the mouse or a gamepad.
pub(super) struct Follow {
    pub look: Option<Look>,
    /// It followed only an input FluxTuber leaves out.
    pub other_input: bool,
    /// How much bigger the layer is at rest, as a share of its size, from its scale mode.
    pub rest_grow: f32,
}

/// The layer's look, whether it followed only an input FluxTuber leaves out, and its growth at
/// rest.
pub(super) fn of(root: Node, layer: Node) -> Follow {
    let none = |other_input| Follow {
        look: None,
        other_input,
        rest_grow: 0.0,
    };
    let old = flag(layer, "followMouse", false);
    let enabled = flag(layer, "trackingEnabled", old);
    let kind = if layer.attribute("trackingType").is_some() {
        number(layer, "trackingType", 0.0) as i64
    } else if enabled {
        MOUSE
    } else {
        0
    };
    if !enabled || kind & (MOUSE | GAMEPAD) == 0 {
        return none(false);
    }
    let stick_ok = number(layer, "trackingAxis", 0.0) as i64 == LEFT_STICK;
    if kind & MOUSE == 0 && !stick_ok {
        return none(true);
    }
    // Without the attribute RahiTuber keeps the layer's own limits when its tracking is on.
    let global = flag(layer, "useGlobalMotion", !enabled);
    let from = match child(root, "GlobalTracking") {
        Some(g) if global => g,
        _ => layer,
    };
    let limit = |key: &str, old: &str, default: f64| {
        let first = number(from, old, default);
        number(from, key, first)
    };
    let x = limit("trackingLimitX", "mouseLimitX", 50.0);
    let y = limit("trackingLimitY", "mouseLimitY", 50.0);
    let turn = number(from, "trackingRotLimitX", 0.0);
    let tilt = number(from, "trackingRotLimitY", 0.0);
    // RahiTuber grows each way by its own pair of numbers, across and down; FluxTuber grows
    // evenly, so each pair is averaged. Its vertical numbers count upwards.
    let pair = |x: &str, y: &str| (number(from, x, 0.0) + number(from, y, 0.0)) / 2.0;
    let across = pair("trackingScaleHorizontalX", "trackingScaleHorizontalY");
    let down = pair("trackingScaleVerticalX", "trackingScaleVerticalY");
    // Its "bottom left" scale modes count from the left and the bottom, 0 to 1, not from the
    // middle: half the growth is there at rest (the part's own size) and half follows the
    // point. In the others "magnitude" grows by how far the point is, whichever way.
    let from_corner = number(from, "trackingScaleMode", 0.0) as i64 >= SCALE_FROM_CORNER;
    let even = !from_corner && number(from, "trackingScaleAbsolute", 0.0) as i64 == 1;
    let (grow_x, grow_y, rest) = if from_corner {
        (across / 2.0, -down / 2.0, (across + down) / 2.0)
    } else if even {
        // How far down or up counts the same, so the upward count no longer turns it round.
        (across, down, 0.0)
    } else {
        (across, -down, 0.0)
    };
    let smooth = number(from, "trackingSmooth", 0.2);
    // Adding 0 turns a rounded -0 into 0.
    let round = |v: f64| ((v * 100.0).round() / 100.0 + 0.0) as f32;
    let grow = |v: f64| round(v.clamp(-0.9, 2.0));
    let max_move = 10_000.0;
    let look = Look {
        x_px: round(x.clamp(-max_move, max_move)),
        y_px: round(y.clamp(-max_move, max_move)),
        turn_deg: round(turn.clamp(-f64::from(MAX_LOOK_TURN), f64::from(MAX_LOOK_TURN))),
        follow_ms: delay(smooth),
        tilt_deg: round(tilt.clamp(-f64::from(MAX_LOOK_TURN), f64::from(MAX_LOOK_TURN))),
        round: flag(from, "followElliptical", false),
        grow_x: grow(grow_x),
        grow_y: grow(grow_y),
        grow_even: even,
    };
    let moves =
        look.x_px != 0.0 || look.y_px != 0.0 || look.turn_deg != 0.0 || look.tilt_deg != 0.0;
    Follow {
        look: moves.then_some(look),
        other_input: false,
        rest_grow: round(rest.clamp(-0.9, 2.0)),
    }
}

/// The time to close two thirds of the way when each frame closes `1 / (1 + 10 × smooth)`
/// of it; `None` when it gets there at once.
fn delay(smooth: f64) -> Option<u32> {
    let share = 1.0 / (1.0 + 10.0 * smooth.max(0.0));
    if share >= 0.999 {
        return None;
    }
    let frames = -1.0 / (1.0 - share).ln();
    Some(((frames * 1000.0 / FRAMES_PER_SECOND).round() as u32).clamp(10, 5000))
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    fn follow(xml: &str) -> Follow {
        let doc = Document::parse(xml).expect("test xml");
        let root = doc.root_element();
        let layer = child(root, "layer").expect("a layer");
        of(root, layer)
    }

    fn look(xml: &str) -> (Option<Look>, bool) {
        let f = follow(xml);
        (f.look, f.other_input)
    }

    #[test]
    fn growing_from_the_corner_or_by_distance() {
        let layer = |mode: u8, absolute: u8| {
            format!(
                r#"<Config><layer trackingEnabled="1" trackingType="1" trackingLimitX="10"
                    trackingScaleMode="{mode}" trackingScaleAbsolute="{absolute}"
                    trackingScaleHorizontalX="0.4" trackingScaleHorizontalY="0.4"
                    trackingScaleVerticalX="0.2" trackingScaleVerticalY="0.2"/></Config>"#
            )
        };
        let middle = follow(&layer(0, 0));
        let l = middle.look.expect("looks");
        assert_eq!(
            (l.grow_x, l.grow_y, l.grow_even, middle.rest_grow),
            (0.4, -0.2, false, 0.0)
        );
        let even = follow(&layer(1, 1)).look.expect("looks");
        assert!(even.grow_even, "magnitude grows whichever way");
        assert_eq!((even.grow_x, even.grow_y), (0.4, 0.2));
        let corner = follow(&layer(2, 1));
        let c = corner.look.expect("looks");
        assert_eq!((c.grow_x, c.grow_y, c.grow_even), (0.2, -0.1, false));
        assert_eq!(corner.rest_grow, 0.3, "half the growth at rest");
    }

    #[test]
    fn a_layer_that_follows_the_mouse_or_a_stick_looks() {
        let own = look(
            r#"<Config><layer trackingEnabled="1" trackingType="2" trackingLimitX="30"
                trackingLimitY="-12" trackingRotLimitX="15" trackingRotLimitY="-5"
                followElliptical="1" trackingSmooth="0.2" trackingScaleHorizontalX="0.1"
                trackingScaleHorizontalY="0.3" trackingScaleVerticalX="0.1" trackingScaleVerticalY="0.1"/></Config>"#,
        );
        let want = Look {
            x_px: 30.0,
            y_px: -12.0,
            turn_deg: 15.0,
            follow_ms: Some(41),
            round: true,
            tilt_deg: -5.0,
            grow_x: 0.2,
            grow_y: -0.1,
            grow_even: false,
        };
        assert_eq!(own, (Some(want), false));
    }

    #[test]
    fn global_limits_and_older_files_are_read() {
        let global = look(
            r#"<Config><GlobalTracking trackingLimitX="20" trackingLimitY="10" trackingSmooth="0"/>
                <layer trackingEnabled="1" trackingType="1" useGlobalMotion="1"/></Config>"#,
        );
        let want = Look {
            x_px: 20.0,
            y_px: 10.0,
            turn_deg: 0.0,
            follow_ms: None,
            round: false,
            tilt_deg: 0.0,
            grow_x: 0.0,
            grow_y: 0.0,
            grow_even: false,
        };
        assert_eq!(global, (Some(want), false));
        let old =
            look(r#"<Config><layer followMouse="1" mouseLimitX="5" mouseLimitY="0"/></Config>"#);
        assert_eq!(old.0.map(|l| (l.x_px, l.y_px)), Some((5.0, 0.0)));
    }

    #[test]
    fn the_right_stick_alone_stands_still_and_nothing_tracked_is_plain() {
        let right =
            r#"<Config><layer trackingEnabled="1" trackingType="2" trackingAxis="1"/></Config>"#;
        assert_eq!(look(right), (None, true));
        let both =
            r#"<Config><layer trackingEnabled="1" trackingType="3" trackingAxis="1"/></Config>"#;
        assert!(look(both).0.is_some(), "the mouse still moves it");
        assert_eq!(look(r#"<Config><layer/></Config>"#), (None, false));
        let off = r#"<Config><layer trackingEnabled="0" trackingType="1"/></Config>"#;
        assert_eq!(look(off), (None, false));
    }
}
