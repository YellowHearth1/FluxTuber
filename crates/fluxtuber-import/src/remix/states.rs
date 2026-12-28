//! Remix states and PNGTuber Plus costumes as FluxTuber expressions.
//!
//! A Remix state keeps a whole copy of each sprite's settings. What shows, and where a sprite
//! sits and how far it is turned, come along: a state that puts a part elsewhere moves it by
//! the change of its `position` and `offset` and turns it by the change of its `rotation`
//! (exact while the part is not turned; a turned one turns round its first state's origin).
//! Other changes, such as another wobble or trail in one state, are reported.

use std::collections::BTreeMap;

use fluxtuber_format::Expression;
use fluxtuber_format::expression::{MAX_NUDGE_DEG, MAX_NUDGE_PX, Nudge};

use crate::godot::Variant;

/// The settings a state may change that come along.
const CARRIED: [&str; 4] = ["visible", "position", "offset", "rotation"];

/// Remix states after the first, as FluxTuber expressions named `state-2`, `state-3` and so on.
pub(super) fn state_expressions(
    shown_in: &[(String, Vec<bool>)],
    moved_in: &[(String, Vec<Nudge>)],
) -> Vec<Expression> {
    expressions(shown_in, moved_in, |k| format!("state-{}", k + 1))
}

/// How far each state moves and turns a sprite from its first state; the first is no move.
pub(super) fn nudges(states: &[Variant]) -> Vec<Nudge> {
    let pair = |s: &Variant, key: &str| s.get(key).and_then(Variant::as_vec2).unwrap_or((0.0, 0.0));
    let turn = |s: &Variant| {
        s.get("rotation")
            .and_then(Variant::as_f64)
            .unwrap_or(0.0)
            .to_degrees()
    };
    let Some(first) = states.first() else {
        return Vec::new();
    };
    let place = |s: &Variant| {
        let (p, o) = (pair(s, "position"), pair(s, "offset"));
        (p.0 + o.0, p.1 + o.1)
    };
    let (x0, y0) = place(first);
    let r0 = turn(first);
    let round = |v: f64, most: f32| {
        let v = (v * 100.0).round() / 100.0 + 0.0;
        if v.is_finite() {
            (v as f32).clamp(-most, most)
        } else {
            0.0
        }
    };
    states
        .iter()
        .map(|s| {
            let (x, y) = place(s);
            Nudge {
                dx: round(x - x0, MAX_NUDGE_PX),
                dy: round(y - y0, MAX_NUDGE_PX),
                turn_deg: round(turn(s) - r0, MAX_NUDGE_DEG),
            }
        })
        .collect()
}

impl super::Builder<'_, '_> {
    /// Keeps how the sprite's states move the parts made from it since `before`, if they do.
    pub(super) fn note_moves(&mut self, before: usize, states: &[Variant]) {
        let moves = nudges(states);
        if moves.iter().all(|n| *n == Nudge::default()) {
            return;
        }
        for draft in &self.drafts[before..] {
            self.moved_in.push((draft.part.id.clone(), moves.clone()));
        }
    }
}

/// Whether a later state changes something about a sprite that does not come along.
pub(super) fn changes_more(states: &[Variant]) -> bool {
    let Some(Variant::Dictionary(first)) = states.first() else {
        return false;
    };
    states[1..].iter().any(|s| {
        let Variant::Dictionary(later) = s else {
            return true;
        };
        later.iter().any(|(k, v)| {
            let carried = k.as_str().is_some_and(|k| CARRIED.contains(&k));
            !carried && first.iter().find(|(fk, _)| fk == k).map(|(_, fv)| fv) != Some(v)
        })
    })
}

/// States after the first (Remix states, PNGTuber Plus costumes) as FluxTuber expressions:
/// which parts each one hides and which parts appear only in it. `name` names state `k`,
/// counted from 0. A part with fewer states keeps its first state's look. States that change
/// no part's visibility, or change it exactly like an earlier state, give no expression.
pub(crate) fn visibility_expressions(
    shown_in: &[(String, Vec<bool>)],
    name: impl Fn(usize) -> String,
) -> Vec<Expression> {
    expressions(shown_in, &[], name)
}

/// The same, with the moves of each state too: `moved_in` holds each moved part's
/// [`nudges`].
fn expressions(
    shown_in: &[(String, Vec<bool>)],
    moved_in: &[(String, Vec<Nudge>)],
    name: impl Fn(usize) -> String,
) -> Vec<Expression> {
    let states = shown_in
        .iter()
        .map(|(_, v)| v.len())
        .chain(moved_in.iter().map(|(_, v)| v.len()))
        .max()
        .unwrap_or(0);
    let at = |v: &[bool], i: usize| v.get(i).or(v.first()).copied().unwrap_or(true);
    let mut out: Vec<Expression> = Vec::new();
    for k in 1..states {
        let mut hide = Vec::new();
        let mut show = Vec::new();
        for (id, v) in shown_in {
            match (at(v, 0), at(v, k)) {
                (true, false) => hide.push(id.clone()),
                (false, true) => show.push(id.clone()),
                _ => {}
            }
        }
        let mut moves = BTreeMap::new();
        for (id, v) in moved_in {
            // A part with fewer states keeps its first state's place.
            let n = v.get(k).copied().unwrap_or_default();
            if n != Nudge::default() {
                moves.insert(id.clone(), n);
            }
        }
        let empty = hide.is_empty() && show.is_empty() && moves.is_empty();
        let seen = out
            .iter()
            .any(|e| e.hide == hide && e.show == show && e.moves == moves);
        if empty || seen {
            continue;
        }
        out.push(Expression {
            name: name(k),
            hide,
            show,
            moves,
            ..Expression::default()
        });
        if out.len() == fluxtuber_format::expression::MAX_EXPRESSIONS {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Nudge, Variant, changes_more, nudges, state_expressions};

    fn state(pairs: &[(&str, Variant)]) -> Variant {
        Variant::Dictionary(
            pairs
                .iter()
                .map(|(k, v)| (Variant::String((*k).into()), v.clone()))
                .collect(),
        )
    }

    #[test]
    fn a_state_that_puts_a_part_elsewhere_moves_it() {
        let first = state(&[
            ("position", Variant::Vector2(10.0, 0.0)),
            ("rotation", Variant::Float(0.0)),
            ("visible", Variant::Bool(true)),
        ]);
        let raised = state(&[
            ("position", Variant::Vector2(12.0, -20.0)),
            ("offset", Variant::Vector2(1.0, 0.0)),
            ("rotation", Variant::Float(std::f64::consts::FRAC_PI_2)),
            ("visible", Variant::Bool(false)),
        ]);
        let n = nudges(&[first.clone(), raised.clone()]);
        assert_eq!(n[0], Nudge::default());
        assert_eq!(
            n[1],
            Nudge {
                dx: 3.0,
                dy: -20.0,
                turn_deg: 90.0
            }
        );
        assert!(
            !changes_more(&[first.clone(), raised]),
            "all of it comes along"
        );
        let wobbly = state(&[("xAmp", Variant::Float(5.0))]);
        assert!(
            changes_more(&[first, wobbly]),
            "a wobble in one state does not"
        );
        let moved = vec![("p1".to_owned(), n)];
        let e = state_expressions(&[("p1".to_owned(), vec![true, true])], &moved);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].moves["p1"].turn_deg, 90.0);
    }

    #[test]
    fn other_states_become_expressions_of_what_shows() {
        let parts = vec![
            ("p1".to_owned(), vec![true, true, true]),
            ("p2".to_owned(), vec![true, false, true]),
            ("p3".to_owned(), vec![false, true, false]),
            // Only one state: it keeps its look in the others.
            ("p4".to_owned(), vec![false]),
        ];
        let e = state_expressions(&parts, &[]);
        assert_eq!(e.len(), 1, "state 3 looks like state 1");
        assert_eq!(e[0].name, "state-2");
        assert_eq!(
            (e[0].hide.clone(), e[0].show.clone()),
            (vec!["p2".into()], vec!["p3".into()])
        );
        assert!(state_expressions(&[("p".into(), vec![true])], &[]).is_empty());
    }
}
