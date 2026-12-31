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
    }
}

/// Remix's outline round the whole model (`model_effects.effect_type` 1), in `effect_color`,
/// `effect_size` pixels thick. Its other whole-model effects (an aura, a CRT screen, hatches and
/// the "hyper" one) are left out.
fn outline(state: &Variant) -> Option<fluxtuber_format::manifest::Outline> {
    let effects = state.get("model_effects")?;
    if effects.get("effect_type").and_then(Variant::as_i64) != Some(1) {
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
    let px = fluxtuber_format::manifest::OUTLINE_PX;
    Some(fluxtuber_format::manifest::Outline {
        color: format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b)),
        width_px: (size as f32).clamp(*px.start(), *px.end()),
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
}
