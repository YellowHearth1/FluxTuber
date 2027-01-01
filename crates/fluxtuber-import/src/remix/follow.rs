//! Remix sprites that follow the mouse or the face tracker, as a part's `look`.
//!
//! Written from what Remix files keep and how Remix describes the movement; no Remix code is
//! used. A newer file (`updated_follow_movement` on the sprite) keeps each way's limits as
//! `pos_x_min` / `pos_x_max`, `pos_y_min` / `pos_y_max` and `rot_min` / `rot_max`, and what drives
//! them in `follow_type` (position) and `follow_type2` (turning): 0 the mouse, 17 the face
//! tracker, 1 a gamepad's left stick, 5 W A S D and 8 the arrow keys (both ways each; 3, 4, 6
//! and 7 take one key pair for both ways at once), other numbers another stick or the shoulder
//! buttons. With the mouse on the right the part goes to the
//! `max` limit, on the left to the `min` one, so a negative `max` follows the other way. An
//! older file keeps one signed number each way, `look_at_mouse_pos` and `look_at_mouse_pos_y`,
//! with the turn in `mouse_rotation` / `mouse_rotation_max`, and always follows the mouse.
//!
//! FluxTuber's look is the same both ways round, so the `max` limit is taken, or minus the
//! `min` one when `max` is 0. What a look follows is one setting for the whole avatar in
//! FluxTuber (the head, the eyes, the mouse, W A S D and the arrows, or a gamepad's left stick),
//! so the mouse, the tracker, the left stick and the keys both ways all become a look.

use fluxtuber_format::{Look, MAX_LOOK_TURN};

use crate::godot::Variant;

/// The mouse, the face tracker and a gamepad's left stick, which FluxTuber's look follows.
const MOUSE: i64 = 0;
const TRACKER: i64 = 17;
const LEFT_STICK: i64 = 1;
const WASD: i64 = 5;
const ARROWS: i64 = 8;
/// Nothing follows (Remix's default).
const NOTHING: i64 = 15;

/// The part's look, and whether it followed another stick, the shoulder buttons or one key pair,
/// which FluxTuber leaves out.
pub(super) fn of(st: &Variant, updated: bool) -> (Option<Look>, bool) {
    let num = |key: &str| st.get(key).and_then(Variant::as_f64).unwrap_or(0.0);
    let one_way = |max: f64, min: f64| if max != 0.0 { max } else { -min };
    let (x, y, turn, other) = if updated {
        let kind = |key: &str| st.get(key).and_then(Variant::as_i64).unwrap_or(NOTHING);
        let follows = |k: i64| [MOUSE, TRACKER, LEFT_STICK, WASD, ARROWS].contains(&k);
        let (moves, turns) = (kind("follow_type"), kind("follow_type2"));
        let (x, y) = if follows(moves) {
            (
                one_way(num("pos_x_max"), num("pos_x_min")),
                one_way(num("pos_y_max"), num("pos_y_min")),
            )
        } else {
            (0.0, 0.0)
        };
        // `pos_invert_x` and `pos_invert_y` move the sprite the other way along that line.
        let flag = |key: &str| st.get(key).and_then(Variant::as_bool).unwrap_or(false);
        let x = if flag("pos_invert_x") { -x } else { x };
        let y = if flag("pos_invert_y") { -y } else { y };
        let turn = if follows(turns) {
            one_way(num("rot_max"), num("rot_min"))
        } else {
            0.0
        };
        let other = (!follows(moves) && moves != NOTHING) || (!follows(turns) && turns != NOTHING);
        (x, y, turn, other)
    } else {
        (
            num("look_at_mouse_pos"),
            num("look_at_mouse_pos_y"),
            one_way(num("mouse_rotation_max"), num("mouse_rotation")),
            false,
        )
    };
    // Adding 0 turns a rounded -0 into 0.
    let round = |v: f64| ((v * 100.0).round() / 100.0 + 0.0) as f32;
    let look = Look {
        x_px: round(x),
        y_px: round(y),
        turn_deg: round(turn.clamp(-f64::from(MAX_LOOK_TURN), f64::from(MAX_LOOK_TURN))),
        follow_ms: delay(num("mouse_delay")),
        round: false,
        tilt_deg: 0.0,
        grow_x: 0.0,
        grow_y: 0.0,
        grow_even: false,
    };
    let moves = look.x_px != 0.0 || look.y_px != 0.0 || look.turn_deg != 0.0;
    (moves.then_some(look), other)
}

/// Remix moves a following sprite `mouse_delay` of the way a frame (0.1 unless set), at 60
/// frames a second: the same as closing two thirds of the gap in `-1000 / 60 / ln(1 - delay)`
/// milliseconds. 1 or more is at once.
fn delay(share: f64) -> Option<u32> {
    let share = if share > 0.0 { share } else { 0.1 };
    if share >= 1.0 {
        return None;
    }
    let ms = -1000.0 / 60.0 / (1.0 - share).ln();
    ms.is_finite()
        .then(|| ms.round().clamp(10.0, 5000.0) as u32)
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
    fn older_files_follow_the_mouse_with_signed_numbers() {
        let st = state(&[
            ("look_at_mouse_pos", Variant::Float(-11.4)),
            ("look_at_mouse_pos_y", Variant::Float(6.0)),
        ]);
        let (look, other) = of(&st, false);
        assert_eq!(
            look,
            Some(Look {
                x_px: -11.4,
                y_px: 6.0,
                turn_deg: 0.0,
                follow_ms: Some(158),
                round: false,
                tilt_deg: 0.0,
                grow_x: 0.0,
                grow_y: 0.0,
                grow_even: false,
            })
        );
        assert!(!other);
        assert_eq!(of(&state(&[]), false), (None, false), "nothing to follow");
    }

    #[test]
    fn the_mouse_delay_becomes_a_catching_up_time() {
        // 0.1 a frame (Remix's own default) closes two thirds of the way in about 158 ms.
        assert_eq!(delay(0.1), Some(158));
        assert_eq!(delay(0.0), Some(158));
        assert_eq!(delay(0.5), Some(24));
        assert_eq!(delay(1.0), None);
    }

    #[test]
    fn an_inverted_follow_moves_the_other_way() {
        let st = state(&[
            ("follow_type", Variant::Int(MOUSE)),
            ("pos_x_max", Variant::Float(12.0)),
            ("pos_y_max", Variant::Float(5.0)),
            ("pos_invert_x", Variant::Bool(true)),
        ]);
        let (look, _) = of(&st, true);
        let look = look.expect("follows");
        assert_eq!((look.x_px, look.y_px), (-12.0, 5.0));
    }

    #[test]
    fn newer_files_follow_the_mouse_the_tracker_or_the_left_stick() {
        let limits = [
            ("pos_x_min", Variant::Float(-8.0)),
            ("pos_x_max", Variant::Float(8.0)),
            ("pos_y_min", Variant::Float(-3.0)),
            ("pos_y_max", Variant::Float(0.0)),
            ("rot_min", Variant::Float(-10.0)),
            ("rot_max", Variant::Float(10.0)),
        ];
        let with = |moves: i64, turns: i64| {
            let mut pairs = limits.to_vec();
            pairs.push(("follow_type", Variant::Int(moves)));
            pairs.push(("follow_type2", Variant::Int(turns)));
            of(&state(&pairs), true)
        };
        let mouse = with(0, 0);
        assert_eq!(
            mouse,
            (
                Some(Look {
                    x_px: 8.0,
                    y_px: 3.0,
                    turn_deg: 10.0,
                    follow_ms: Some(158),
                    round: false,
                    tilt_deg: 0.0,
                    grow_x: 0.0,
                    grow_y: 0.0,
                    grow_even: false,
                }),
                false
            )
        );
        assert_eq!(
            with(17, 15).0.map(|l| l.turn_deg),
            Some(0.0),
            "the tracker moves it"
        );
        assert_eq!(
            with(1, 1),
            mouse,
            "the left stick moves it as the mouse would"
        );
        assert_eq!(with(5, 8), mouse, "so do W A S D and the arrows");
        // One key pair or the right stick drive it: it stands still, with a warning.
        assert_eq!(with(3, 15), (None, true));
        assert_eq!(with(2, 15), (None, true));
        assert_eq!(with(15, 15), (None, false), "nothing drives it");
    }
}
