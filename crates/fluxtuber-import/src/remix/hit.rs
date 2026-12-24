//! Remix sprites that react to thrown things (`can_be_hit`) as a FluxTuber `hit`. Remix turns
//! such a sprite by `reaction_strength` radians for a thing of mass 1 and lets the turn fade by a
//! tenth every frame, which is about half a second at 60 frames a second; it does not push it.

use fluxtuber_format::manifest::{Hit, MAX_HIT_TURN};

use crate::godot::Variant;

/// `reaction_strength` of a sprite that does not set it.
const DEFAULT_STRENGTH: f64 = 0.5;
/// How long Remix's turn takes to fade to almost nothing.
const FADE_MS: u32 = 500;

/// How a sprite's state reacts to a hit, if it can be hit.
pub(super) fn of(st: &Variant) -> Option<Hit> {
    if !st
        .get("can_be_hit")
        .and_then(Variant::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let strength = st
        .get("reaction_strength")
        .and_then(Variant::as_f64)
        .filter(|n| n.is_finite())
        .unwrap_or(DEFAULT_STRENGTH);
    let turn = (strength.to_degrees() as f32).clamp(-MAX_HIT_TURN, MAX_HIT_TURN);
    Some(Hit {
        push_px: 0.0,
        turn_deg: (turn * 10.0).round() / 10.0,
        duration_ms: FADE_MS,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(pairs: Vec<(&str, Variant)>) -> Variant {
        Variant::Dictionary(
            pairs
                .into_iter()
                .map(|(k, v)| (Variant::String(k.into()), v))
                .collect(),
        )
    }

    #[test]
    fn a_sprite_that_can_be_hit_turns_by_its_strength() {
        let hit = of(&state(vec![("can_be_hit", Variant::Bool(true))])).expect("hit");
        assert_eq!(
            (hit.push_px, hit.turn_deg, hit.duration_ms),
            (0.0, 28.6, 500)
        );
        let strong = state(vec![
            ("can_be_hit", Variant::Bool(true)),
            ("reaction_strength", Variant::Float(5.0)),
        ]);
        assert_eq!(of(&strong).expect("hit").turn_deg, MAX_HIT_TURN);
        let off = state(vec![
            ("can_be_hit", Variant::Bool(false)),
            ("reaction_strength", Variant::Float(1.0)),
        ]);
        assert_eq!(of(&off), None);
        assert_eq!(of(&state(vec![])), None);
    }
}
