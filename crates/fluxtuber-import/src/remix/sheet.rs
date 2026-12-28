//! Remix sprite sheets: a sprite's picture cut into `hframes` × `vframes` frames.

use fluxtuber_format::Sheet;
use fluxtuber_format::manifest::{MAX_SHEET_FPS, MAX_SHEET_FRAMES, MAX_SHEET_SIDE};

use crate::godot::Variant;

/// The sheet of a sprite's state and whether it had to be simplified. A sheet is played at
/// `animation_speed` frames a second, once when `one_shot`, or stands on `frame` when it is
/// `non_animated_sheet`. A mouth from advanced lip sync is Remix's strip of 14 frames, standing
/// on its silent frame (see [`super::lips`]). Frames that follow the mouse are not carried
/// over: the part then stands on its first frame. Too many frames give none.
/// Whether a sprite is a mouth for Remix's advanced lip sync.
pub(super) fn lips(st: &Variant) -> bool {
    st.get("advanced_lipsync")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
}

pub(super) fn of(st: &Variant) -> (Option<Sheet>, bool) {
    let int = |key: &str, default: i64| st.get(key).and_then(Variant::as_i64).unwrap_or(default);
    let flag = |key: &str| st.get(key).and_then(Variant::as_bool).unwrap_or(false);
    if flag("advanced_lipsync") {
        // Remix cuts the strip into 14 frames whatever the file says.
        return (Some(super::lips::silent()), false);
    }
    let columns = int("hframes", 1).clamp(1, i64::from(MAX_SHEET_SIDE)) as u32;
    let rows = int("vframes", 1).clamp(1, i64::from(MAX_SHEET_SIDE)) as u32;
    let frames = columns * rows;
    if frames <= 1 {
        return (None, false);
    }
    if frames > MAX_SHEET_FRAMES {
        return (None, true);
    }
    let still_on = |frame: i64| Sheet {
        columns,
        rows,
        fps: 0.0,
        once: false,
        restart: false,
        frame: frame.clamp(0, i64::from(frames) - 1) as u32,
    };
    if flag("animate_to_mouse") {
        return (Some(still_on(0)), true);
    }
    if flag("non_animated_sheet") {
        return (Some(still_on(int("frame", 0))), false);
    }
    let fps = st
        .get("animation_speed")
        .and_then(Variant::as_f64)
        .unwrap_or(1.0)
        .clamp(0.0, f64::from(MAX_SHEET_FPS)) as f32;
    let sheet = Sheet {
        columns,
        rows,
        fps,
        once: flag("one_shot"),
        restart: false,
        frame: 0,
    };
    (Some(sheet), false)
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
    fn remix_sheets_play_stand_still_or_are_simplified() {
        let (sheet, simplified) = of(&state(&[
            ("hframes", Variant::Int(4)),
            ("vframes", Variant::Int(2)),
            ("animation_speed", Variant::Float(8.0)),
            ("one_shot", Variant::Bool(true)),
        ]));
        let sheet = sheet.expect("a sheet");
        assert_eq!(
            (sheet.columns, sheet.rows, sheet.fps, sheet.once),
            (4, 2, 8.0, true)
        );
        assert!(!simplified);

        let (still, _) = of(&state(&[
            ("hframes", Variant::Int(3)),
            ("non_animated_sheet", Variant::Bool(true)),
            ("frame", Variant::Int(9)),
        ]));
        let still = still.expect("a sheet");
        assert_eq!(
            (still.fps, still.frame),
            (0.0, 2),
            "the frame is kept inside the sheet"
        );

        let (lips, simplified) = of(&state(&[
            ("hframes", Variant::Int(6)),
            ("advanced_lipsync", Variant::Bool(true)),
        ]));
        assert_eq!(
            lips.map(|s| (s.columns, s.fps, s.frame)),
            Some((14, 0.0, 13)),
            "Remix's strip of 14, on its silent frame"
        );
        assert!(!simplified, "the mouths come along");

        assert_eq!(of(&state(&[("hframes", Variant::Int(1))])), (None, false));
        assert!(of(&state(&[])).0.is_none());
    }
}
