//! Whole-avatar effects of a Remix avatar, read from its first state in `settings_dict`.

use fluxtuber_format::{Blink, Bounce, BounceKind, Effects};

use crate::godot::Variant;
use crate::rig::round2;

/// Upper limit for an imported jump, so a wild physics setting cannot throw the avatar off screen.
const MAX_IMPORTED_JUMP_PX: f64 = 200.0;

/// Longest imported jump in milliseconds.
const MAX_IMPORTED_JUMP_MS: f64 = 2000.0;

/// Whole-avatar movement. Remix's "Bouncy" talking animation throws the avatar up with speed
/// `bounce_energy` against `bounce_gravity`, so the jump is `energy² / (2 · gravity)` pixels high
/// and lasts `2 · energy / gravity` seconds.
pub(super) fn read(root: &Variant) -> Effects {
    let settings = root.get("settings_dict");
    let first_state = match settings.and_then(|s| s.get("states")) {
        Some(Variant::Array(states)) => states.first(),
        _ => None,
    };
    let bounce = first_state.and_then(|state| {
        let anim = state.get("current_mo_anim").and_then(Variant::as_str)?;
        if !anim.contains("Bounc") {
            return None;
        }
        let params = state.get("state_param_mo")?;
        let energy = params.get("bounce_energy").and_then(Variant::as_f64)?;
        let gravity = params.get("bounce_gravity").and_then(Variant::as_f64)?;
        (energy > 0.0 && gravity > 0.0).then(|| Bounce {
            height_px: round2((energy * energy / (2.0 * gravity)).min(MAX_IMPORTED_JUMP_PX)) as f32,
            duration_ms: (2000.0 * energy / gravity).clamp(100.0, MAX_IMPORTED_JUMP_MS) as u32,
            kind: BounceKind::Start,
            shift_px: 0.0,
            turn_deg: 0.0,
            grow: 0.0,
        })
    });
    let darken = settings
        .and_then(|s| s.get("darken"))
        .and_then(Variant::as_bool)
        .unwrap_or(false);
    let dim = darken
        .then(|| settings.and_then(|s| s.get("dim_color")))
        .flatten()
        .and_then(|c| match c {
            Variant::Color([r, g, b, _]) => {
                Some(round2(f64::from(r + g + b) / 3.0).clamp(0.0, 1.0) as f32)
            }
            _ => None,
        });
    Effects {
        bounce_on_talk: bounce,
        brighten_on_talk: None,
        dim_when_silent: dim,
        scream: None,
        pixel_art: false,
        bounce_on_mood: false,
        squish_on_blink: first_state.and_then(squish),
        blink: Some(Blink {
            interval_ms: 4000,
            duration_ms: 150,
        }),
        light: None,
        outline: first_state.and_then(outline),
        shadow: None,
        aura: first_state.and_then(aura),
        screen: first_state.and_then(screen),
        hatch: first_state.and_then(hatch),
    }
}

/// Remix's whole-model effect of one type: its `effect_size` and `effect_color` as `#rrggbb`.
fn model_effect(state: &Variant, kind: i64) -> Option<(f32, String)> {
    let effects = state.get("model_effects")?;
    if effects.get("effect_type").and_then(Variant::as_i64) != Some(kind) {
        return None;
    }
    let size = effects
        .get("effect_size")
        .and_then(Variant::as_f64)
        .unwrap_or(1.0);
    let [r, g, b, _] = match effects.get("effect_color") {
        Some(Variant::Color(c)) => *c,
        _ => [1.0; 4],
    };
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some((
        size as f32,
        format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b)),
    ))
}

/// Remix's outline round the whole model (`model_effects.effect_type` 1), in `effect_color`,
/// `effect_size` pixels thick. Its other whole-model effects come along too (below).
fn outline(state: &Variant) -> Option<fluxtuber_format::manifest::Outline> {
    let (size, color) = model_effect(state, 1)?;
    let px = fluxtuber_format::manifest::OUTLINE_PX;
    Some(fluxtuber_format::manifest::Outline {
        color,
        width_px: size.clamp(*px.start(), *px.end()),
    })
}

/// Remix's aura (`effect_type` 2): flames of colour rising round the model. It comes along as
/// FluxTuber's own aura, a flickering glow in `effect_color`, reaching about four times
/// `effect_size`; Remix's moving colour gradient is not kept. Its "hyper" effect (5) is the same
/// flames over the model too: it comes along as a wider aura that flickers fully.
fn aura(state: &Variant) -> Option<fluxtuber_format::manifest::Aura> {
    let (reach, flicker, (size, color)) = model_effect(state, 2)
        .map(|found| (4.0, 0.7, found))
        .or_else(|| model_effect(state, 5).map(|found| (6.0, 1.0, found)))?;
    let px = fluxtuber_format::manifest::AURA_PX;
    Some(fluxtuber_format::manifest::Aura {
        color,
        size_px: (size * reach).clamp(*px.start(), *px.end()),
        flicker,
    })
}

/// Remix's CRT screen (`effect_type` 3): the model on an old screen, with lines, colours
/// pulled apart by `aberration` and a band rolling down at `roll_speed`. It comes along as
/// FluxTuber's own screen: Remix's default aberration, 0.03, stands for 3 pixels apart, and any
/// roll for a band of medium brightness. Like Remix's, it is drawn on the model's own shape.
/// The screen's noise, grille and curve are not kept.
fn screen(state: &Variant) -> Option<fluxtuber_format::manifest::Screen> {
    let effects = state.get("model_effects")?;
    if effects.get("effect_type").and_then(Variant::as_i64) != Some(3) {
        return None;
    }
    let number = |key: &str, default: f64| {
        effects
            .get(key)
            .and_then(Variant::as_f64)
            .unwrap_or(default)
    };
    let split = (number("aberration", 0.03).abs() * 100.0) as f32;
    let rolls = number("roll_speed", 8.0) > 0.0;
    Some(fluxtuber_format::manifest::Screen {
        // Remix draws the screen on the model's own shape, not as a box round it.
        background: None,
        lines: 0.4,
        split_px: split.clamp(0.0, fluxtuber_format::manifest::SCREEN_SPLIT_PX),
        roll: if rolls { 0.3 } else { 0.0 },
    })
}

/// Remix's hatches (`effect_type` 4): slanted strokes in `effect_color` across the model. They
/// come along as FluxTuber's own hatching, falling lines of medium strength; Remix's wobble
/// along each stroke and the frame round the model are not kept.
fn hatch(state: &Variant) -> Option<fluxtuber_format::manifest::Hatch> {
    let (_, color) = model_effect(state, 4)?;
    Some(fluxtuber_format::manifest::Hatch {
        color,
        spacing_px: 12.0,
        opacity: 0.5,
        rising: false,
    })
}

/// Remix's squash on blinking: the avatar's height drops to 1 / `squish_amount`, rises to
/// `squish_amount` and settles back, so the share is how far that amount is from 1.
fn squish(state: &Variant) -> Option<f32> {
    if !state
        .get("should_squish")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let amount = state.get("squish_amount").and_then(Variant::as_f64)?;
    let share = if amount >= 1.0 {
        amount - 1.0
    } else {
        1.0 / amount - 1.0
    };
    (share.is_finite() && share >= 0.01).then(|| {
        (share.min(f64::from(fluxtuber_format::manifest::MAX_SQUISH)) * 100.0).round() as f32
            / 100.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_squash_on_blinking_keeps_its_strength() {
        let state = |on: bool, amount: f64| {
            Variant::Dictionary(vec![
                (Variant::String("should_squish".into()), Variant::Bool(on)),
                (
                    Variant::String("squish_amount".into()),
                    Variant::Float(amount),
                ),
            ])
        };
        assert_eq!(squish(&state(true, 1.2)), Some(0.2));
        assert_eq!(
            squish(&state(true, 0.8)),
            Some(0.25),
            "below one squeezes the other way first"
        );
        assert_eq!(
            squish(&state(true, 3.0)),
            Some(0.5),
            "at most half the height"
        );
        assert_eq!(squish(&state(true, 1.0)), None);
        assert_eq!(squish(&state(false, 1.2)), None);
    }

    #[test]
    fn the_outline_and_the_aura_come_along() {
        let state = |kind: i64| {
            Variant::Dictionary(vec![(
                Variant::String("model_effects".into()),
                Variant::Dictionary(vec![
                    (Variant::String("effect_type".into()), Variant::Int(kind)),
                    (Variant::String("effect_size".into()), Variant::Float(5.0)),
                    (
                        Variant::String("effect_color".into()),
                        Variant::Color([1.0, 0.5, 0.0, 1.0]),
                    ),
                ]),
            )])
        };
        let line = outline(&state(1)).expect("outline");
        assert_eq!((line.color.as_str(), line.width_px), ("#ff8000", 5.0));
        assert!(aura(&state(1)).is_none());
        let glow = aura(&state(2)).expect("aura");
        assert_eq!((glow.color.as_str(), glow.size_px), ("#ff8000", 20.0));
        assert!(glow.is_valid());
        assert!(outline(&state(2)).is_none());
        assert!(outline(&state(3)).is_none() && aura(&state(3)).is_none());
        let crt = screen(&state(3)).expect("the CRT screen");
        assert_eq!((crt.split_px, crt.roll), (3.0, 0.3), "Remix's defaults");
        assert!(crt.is_valid());
        assert!(screen(&state(2)).is_none());
        let lines = hatch(&state(4)).expect("the hatches");
        assert_eq!(lines.color, "#ff8000");
        assert!(lines.is_valid() && hatch(&state(3)).is_none());
        let hyper = aura(&state(5)).expect("hyper");
        assert_eq!((hyper.size_px, hyper.flicker), (30.0, 1.0));
    }
}
