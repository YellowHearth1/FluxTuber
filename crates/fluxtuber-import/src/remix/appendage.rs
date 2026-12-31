//! Remix appendages (`sprite_type` `WiggleApp`): a picture drawn along a chain of joints, like a
//! tail, as a FluxTuber part that bends (`bend`).
//!
//! Remix lays the picture along a line that starts at the sprite and runs `wiggle_segm` joints
//! of `segm_length` each, at `appendage_angle` degrees, `width` wide; the picture's width runs
//! along the line. Each joint bends at most `wiggle_max_angle` from the one before and curls by
//! `wiggle_curve` at rest; `auto_wag` swings that curl by `sin(tick × wag_freq) × wag_speed`.

use fluxtuber_format::manifest::{BEND_SEGMENTS, BEND_STIFFNESS, Bend, MAX_BEND_DEG, WAG_MS, Wag};

use crate::godot::Variant;

/// An appendage as FluxTuber draws it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Appendage {
    pub bend: Bend,
    /// How long and how wide Remix draws the picture, in its pixels.
    pub length: f64,
    pub width: f64,
    /// The turn of the line at rest, in degrees, on top of the sprite's own.
    pub turn_deg: f64,
    /// Something Remix does that FluxTuber's bending does not: a closed loop, a repeated
    /// picture or gravity, which is only roughly the same.
    pub simplified: bool,
    /// The `sprite_id` of the sprite its far end is tied to (`anchor_id`), if any.
    pub anchor: Option<i64>,
}

fn clamp(n: f64, lo: f64, hi: f64) -> f32 {
    if n.is_finite() {
        n.clamp(lo, hi) as f32
    } else {
        lo as f32
    }
}

/// The appendage of a `WiggleApp` sprite's state. `ticks_per_second` is how fast Remix's clock
/// runs: once a second when it counts time, else once a frame.
pub(super) fn of(st: &Variant, ticks_per_second: f64) -> Appendage {
    let num = |key: &str, default: f64| st.get(key).and_then(Variant::as_f64).unwrap_or(default);
    let flag = |key: &str| st.get(key).and_then(Variant::as_bool).unwrap_or(false);
    let segments = num("wiggle_segm", 5.0).round();
    let segment_length = num("segm_length", 30.0);
    let (_, gravity_y) = st
        .get("wiggle_gravity")
        .and_then(Variant::as_vec2)
        .unwrap_or((0.0, 0.0));
    let wag = flag("auto_wag").then(|| {
        let freq = num("wag_freq", 0.02).abs() * ticks_per_second;
        let period_ms = if freq > 0.0 {
            (std::f64::consts::TAU / freq * 1000.0).round()
        } else {
            f64::from(*WAG_MS.end())
        };
        Wag {
            deg: clamp(
                num("wag_speed", 0.5).abs().to_degrees(),
                0.0,
                f64::from(MAX_BEND_DEG),
            ),
            period_ms: period_ms.clamp(f64::from(*WAG_MS.start()), f64::from(*WAG_MS.end())) as u32,
        }
    });
    let bend = Bend {
        segments: segments.clamp(
            f64::from(*BEND_SEGMENTS.start()),
            f64::from(*BEND_SEGMENTS.end()),
        ) as u8,
        stiffness: clamp(
            num("wiggle_stiff", 20.0),
            f64::from(*BEND_STIFFNESS.start()),
            f64::from(*BEND_STIFFNESS.end()),
        ),
        // Remix damps from 0 up, 5 by default; FluxTuber from 0 (swings on) to 1 (no swinging
        // past), a half by default.
        damping: clamp(num("damping", 5.0) / 10.0, 0.0, 1.0),
        gravity: clamp(gravity_y / 100.0, -1.0, 1.0),
        max_deg: clamp(
            num("wiggle_max_angle", 0.5).to_degrees(),
            1.0,
            f64::from(MAX_BEND_DEG),
        ),
        curl_deg: clamp(
            num("wiggle_curve", 0.0).to_degrees(),
            -f64::from(MAX_BEND_DEG) / 2.0,
            f64::from(MAX_BEND_DEG) / 2.0,
        ),
        wag,
        end_at: None,
    };
    let anchor = st.get("anchor_id").and_then(Variant::as_i64);
    let repeated = num("tile", 2.0) == 1.0;
    Appendage {
        bend,
        length: segments.max(1.0) * segment_length,
        width: num("width", 80.0),
        turn_deg: num("appendage_angle", 0.0),
        simplified: flag("wiggle_closed_loop")
            || repeated
            || gravity_y != 0.0
            || !(f64::from(*BEND_SEGMENTS.start())..=f64::from(*BEND_SEGMENTS.end()))
                .contains(&segments),
        anchor,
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
    fn the_demo_tail_bends_and_wags() {
        // As the Pickle demo model's tail is saved, with Remix's clock counting seconds.
        let st = state(&[
            ("wiggle_segm", Variant::Int(5)),
            ("segm_length", Variant::Int(71)),
            ("width", Variant::Float(139.8)),
            ("wiggle_curve", Variant::Int(0)),
            ("wiggle_stiff", Variant::Float(15.0)),
            ("wiggle_max_angle", Variant::Float(0.5)),
            ("wiggle_gravity", Variant::Vector2(0.0, 0.0)),
            ("damping", Variant::Int(5)),
            ("auto_wag", Variant::Bool(true)),
            ("wag_speed", Variant::Float(0.5)),
            ("wag_freq", Variant::Float(2.0)),
            ("tile", Variant::Int(2)),
            ("appendage_angle", Variant::Float(0.0)),
            ("anchor_id", Variant::Nil),
        ]);
        let a = of(&st, 1.0);
        assert_eq!((a.length, a.width, a.turn_deg), (355.0, 139.8, 0.0));
        assert!(!a.simplified);
        let b = a.bend;
        assert_eq!(
            (b.segments, b.stiffness, b.damping, b.gravity),
            (5, 15.0, 0.5, 0.0)
        );
        assert!((b.max_deg - 28.65).abs() < 0.01, "{b:?}");
        assert_eq!(b.curl_deg, 0.0);
        let Some(wag) = b.wag else { panic!("wags") };
        assert!((wag.deg - 28.65).abs() < 0.01);
        // sin(t × 2) goes round once in π seconds.
        assert_eq!(wag.period_ms, 3142);
        assert!(b.is_valid());
    }

    #[test]
    fn a_frame_clock_and_odd_settings_still_give_a_valid_bend() {
        let st = state(&[
            ("wiggle_segm", Variant::Float(40.0)),
            ("wiggle_stiff", Variant::Float(1e9)),
            ("wiggle_max_angle", Variant::Float(9.0)),
            ("wiggle_curve", Variant::Float(-3.0)),
            ("wiggle_gravity", Variant::Vector2(0.0, 980.0)),
            ("auto_wag", Variant::Bool(true)),
            ("wag_freq", Variant::Float(0.02)),
            ("anchor_id", Variant::Int(7)),
        ]);
        let a = of(&st, 60.0);
        assert!(a.bend.is_valid(), "{:?}", a.bend);
        assert!(a.simplified, "too many joints and gravity");
        assert_eq!(a.anchor, Some(7), "tied to another sprite");
        assert_eq!(a.bend.segments, 16);
        assert_eq!(a.bend.gravity, 1.0);
        // 0.02 a frame at 60 frames a second goes round in about 5.2 seconds.
        assert_eq!(a.bend.wag.map(|w| w.period_ms), Some(5236));
        assert!(of(&state(&[]), 60.0).bend.wag.is_none());
    }
}
