//! Which expression and which toggles each avatar shows now (docs/PLAN-PNGTUBER.md Stage B).
//! The server keeps this in memory and tells every overlay, so all OBS scenes that show one
//! friend agree; a restarted server starts everyone as drawn.

use std::collections::{BTreeMap, BTreeSet};

use fluxtuber_format::expression::{self, Expression, Toggle};
use serde::{Deserialize, Serialize};

/// What one avatar shows now. A missing `toggles` means "as the file starts them".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Mood {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggles: Option<BTreeSet<String>>,
}

impl Mood {
    /// As drawn, with the file's own toggles.
    pub fn is_plain(&self) -> bool {
        self.expression.is_none() && self.toggles.is_none()
    }
}

/// Why a change was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MoodError {
    #[error("the avatar has no expression {0:?}")]
    UnknownExpression(String),
    #[error("the avatar has no toggle {0:?}")]
    UnknownToggle(String),
    #[error("the avatar has no group of toggles {0:?}")]
    UnknownGroup(String),
}

/// The mood after switching to `name`, or back to the avatar as drawn with `None`.
pub fn with_expression(
    mood: &Mood,
    expressions: &[Expression],
    name: Option<&str>,
) -> Result<Mood, MoodError> {
    if let Some(name) = name
        && !expressions.iter().any(|e| e.name == name)
    {
        return Err(MoodError::UnknownExpression(name.to_owned()));
    }
    Ok(Mood {
        expression: name.map(str::to_owned),
        toggles: mood.toggles.clone(),
    })
}

/// The mood after a toggle changes: `on` sets it, `None` flips it. Switching one on switches
/// the rest of its group off.
pub fn with_toggle(
    mood: &Mood,
    toggles: &[Toggle],
    name: &str,
    on: Option<bool>,
) -> Result<Mood, MoodError> {
    if !toggles.iter().any(|t| t.name == name) {
        return Err(MoodError::UnknownToggle(name.to_owned()));
    }
    let now = mood
        .toggles
        .clone()
        .unwrap_or_else(|| expression::toggles_at_start(toggles));
    let next = match on {
        Some(wanted) if now.contains(name) == wanted => now,
        _ => expression::flip(toggles, &now, name),
    };
    Ok(Mood {
        expression: mood.expression.clone(),
        toggles: Some(next),
    })
}

/// The mood after one step round the expressions, for a single button: as drawn, then each
/// expression in the file's order, then as drawn again.
pub fn with_next_expression(mood: &Mood, expressions: &[Expression]) -> Mood {
    let at = mood
        .expression
        .as_deref()
        .and_then(|now| expressions.iter().position(|e| e.name == now));
    let next = match at {
        None => expressions.first(),
        Some(i) => expressions.get(i + 1),
    };
    Mood {
        expression: next.map(|e| e.name.clone()),
        toggles: mood.toggles.clone(),
    }
}

/// The mood after one step round a group of toggles, for a single button: none of them, then
/// each in the file's order, then none again.
pub fn with_next_in_group(mood: &Mood, toggles: &[Toggle], group: &str) -> Result<Mood, MoodError> {
    let members: Vec<&Toggle> = toggles
        .iter()
        .filter(|t| t.group.as_deref() == Some(group))
        .collect();
    if members.is_empty() {
        return Err(MoodError::UnknownGroup(group.to_owned()));
    }
    let mut now = mood
        .toggles
        .clone()
        .unwrap_or_else(|| expression::toggles_at_start(toggles));
    let at = members.iter().position(|t| now.contains(&t.name));
    for t in &members {
        now.remove(&t.name);
    }
    let next = match at {
        None => members.first(),
        Some(i) => members.get(i + 1),
    };
    if let Some(t) = next {
        now.insert(t.name.clone());
    }
    Ok(Mood {
        expression: mood.expression.clone(),
        toggles: Some(now),
    })
}

/// Moods by Fluxer user ID; people shown as drawn are not stored.
#[derive(Debug, Default)]
pub struct Moods(BTreeMap<String, Mood>);

impl Moods {
    /// The mood of one person, plain when nothing was switched.
    pub fn get(&self, id: &str) -> Mood {
        self.0.get(id).cloned().unwrap_or_default()
    }

    /// Stores a mood; returns whether it changed.
    pub fn set(&mut self, id: &str, mood: Mood) -> bool {
        if self.get(id) == mood {
            return false;
        }
        if mood.is_plain() {
            self.0.remove(id);
        } else {
            self.0.insert(id.to_owned(), mood);
        }
        true
    }

    /// Everyone whose avatar is not shown as drawn.
    pub fn all(&self) -> &BTreeMap<String, Mood> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toggle(name: &str, group: Option<&str>, on: bool) -> Toggle {
        Toggle {
            name: name.into(),
            label: None,
            parts: vec!["p".into()],
            on,
            group: group.map(str::to_owned),
        }
    }

    fn names(list: &[&str]) -> Option<BTreeSet<String>> {
        Some(list.iter().map(|s| (*s).to_owned()).collect())
    }

    #[test]
    fn expressions_must_exist_and_none_goes_back() {
        let moods = [Expression {
            name: "sad".into(),
            hide: vec!["p".into()],
            ..Expression::default()
        }];
        let sad = with_expression(&Mood::default(), &moods, Some("sad")).expect("sad");
        assert_eq!(sad.expression.as_deref(), Some("sad"));
        assert_eq!(
            with_expression(&sad, &moods, Some("glad")),
            Err(MoodError::UnknownExpression("glad".into()))
        );
        assert!(
            with_expression(&sad, &moods, None)
                .expect("plain")
                .is_plain()
        );
    }

    #[test]
    fn toggles_flip_set_and_take_turns() {
        let list = [
            toggle("glasses", None, true),
            toggle("cap", Some("hats"), false),
            toggle("crown", Some("hats"), false),
        ];
        let plain = Mood::default();
        let m = with_toggle(&plain, &list, "cap", None).expect("cap");
        assert_eq!(m.toggles, names(&["cap", "glasses"]));
        let m = with_toggle(&m, &list, "crown", Some(true)).expect("crown");
        assert_eq!(m.toggles, names(&["crown", "glasses"]));
        // Asking for what is already so changes nothing.
        let same = with_toggle(&m, &list, "crown", Some(true)).expect("crown again");
        assert_eq!(same, m);
        let m = with_toggle(&m, &list, "glasses", Some(false)).expect("glasses");
        assert_eq!(m.toggles, names(&["crown"]));
        assert!(with_toggle(&m, &list, "hat", None).is_err());
    }

    #[test]
    fn one_button_goes_round_the_expressions() {
        let moods = ["sad", "glad"].map(|name| Expression {
            name: name.into(),
            hide: vec!["p".into()],
            ..Expression::default()
        });
        let mut m = Mood {
            expression: None,
            toggles: names(&["cap"]),
        };
        let mut seen = Vec::new();
        for _ in 0..4 {
            m = with_next_expression(&m, &moods);
            seen.push(m.expression.clone());
        }
        let expected = [Some("sad"), Some("glad"), None, Some("sad")];
        assert_eq!(seen, expected.map(|e| e.map(str::to_owned)));
        assert_eq!(m.toggles, names(&["cap"]), "toggles stay");
        // An expression the avatar no longer has starts the round again.
        let gone = Mood {
            expression: Some("old".into()),
            toggles: None,
        };
        assert_eq!(
            with_next_expression(&gone, &moods).expression.as_deref(),
            Some("sad")
        );
        assert!(with_next_expression(&gone, &[]).is_plain());
    }

    #[test]
    fn one_button_goes_round_a_group_of_toggles() {
        let list = [
            toggle("glasses", None, true),
            toggle("cap", Some("hats"), false),
            toggle("crown", Some("hats"), false),
        ];
        let mut m = Mood::default();
        let mut seen = Vec::new();
        for _ in 0..4 {
            m = with_next_in_group(&m, &list, "hats").expect("hats");
            seen.push(m.toggles.clone());
        }
        assert_eq!(
            seen,
            [
                names(&["cap", "glasses"]),
                names(&["crown", "glasses"]),
                names(&["glasses"]),
                names(&["cap", "glasses"]),
            ]
        );
        assert_eq!(
            with_next_in_group(&m, &list, "shoes"),
            Err(MoodError::UnknownGroup("shoes".into()))
        );
    }

    #[test]
    fn plain_moods_are_not_stored() {
        let mut moods = Moods::default();
        let sad = Mood {
            expression: Some("sad".into()),
            toggles: None,
        };
        assert!(moods.set("1", sad.clone()));
        assert!(!moods.set("1", sad), "the same mood twice is no change");
        assert_eq!(moods.all().len(), 1);
        assert!(moods.set("1", Mood::default()));
        assert!(moods.all().is_empty());
    }
}
