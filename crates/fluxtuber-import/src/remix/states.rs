//! Remix states and PNGTuber Plus costumes as FluxTuber expressions.

use fluxtuber_format::Expression;

/// Remix states after the first, as FluxTuber expressions named `state-2`, `state-3` and so on.
pub(super) fn state_expressions(shown_in: &[(String, Vec<bool>)]) -> Vec<Expression> {
    visibility_expressions(shown_in, |k| format!("state-{}", k + 1))
}

/// States after the first (Remix states, PNGTuber Plus costumes) as FluxTuber expressions:
/// which parts each one hides and which parts appear only in it. `name` names state `k`,
/// counted from 0. A part with fewer states keeps its first state's look. States that change
/// no part's visibility, or change it exactly like an earlier state, give no expression.
pub(crate) fn visibility_expressions(
    shown_in: &[(String, Vec<bool>)],
    name: impl Fn(usize) -> String,
) -> Vec<Expression> {
    let states = shown_in.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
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
        let empty = hide.is_empty() && show.is_empty();
        let seen = out.iter().any(|e| e.hide == hide && e.show == show);
        if empty || seen {
            continue;
        }
        out.push(Expression {
            name: name(k),
            hide,
            show,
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
    use super::state_expressions;

    #[test]
    fn other_states_become_expressions_of_what_shows() {
        let parts = vec![
            ("p1".to_owned(), vec![true, true, true]),
            ("p2".to_owned(), vec![true, false, true]),
            ("p3".to_owned(), vec![false, true, false]),
            // Only one state: it keeps its look in the others.
            ("p4".to_owned(), vec![false]),
        ];
        let e = state_expressions(&parts);
        assert_eq!(e.len(), 1, "state 3 looks like state 1");
        assert_eq!(e[0].name, "state-2");
        assert_eq!(
            (e[0].hide.clone(), e[0].show.clone()),
            (vec!["p2".into()], vec!["p3".into()])
        );
        assert!(state_expressions(&[("p".into(), vec![true])]).is_empty());
    }
}
