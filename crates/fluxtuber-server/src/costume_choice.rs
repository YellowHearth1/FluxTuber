//! Per-person costume choices (docs/effects/SPEC.md §6.4): for one effect and one person, the
//! streamer may pick another of that person's avatar costumes, or no costume at all. They live
//! in the server's settings, not in the shareable effect file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Longest costume name kept, as in the avatar file.
const MAX_NAME_CHARS: usize = 64;

/// What one person wears when an effect puts a costume on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostumeChoice {
    /// One of the person's own avatar costumes, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub costume: Option<String>,
    /// No costume for this person.
    #[serde(default, skip_serializing_if = "is_false")]
    pub skip: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl CostumeChoice {
    /// Whether the choice says exactly one thing: a costume name, or to skip.
    pub fn check(&self) -> Result<(), String> {
        match (&self.costume, self.skip) {
            (Some(name), false)
                if !name.trim().is_empty() && name.chars().count() <= MAX_NAME_CHARS =>
            {
                Ok(())
            }
            (None, true) => Ok(()),
            _ => Err("a costume choice names one costume or skips".into()),
        }
    }
}

/// Choices by effect id, then by Fluxer ID.
pub type CostumeChoices = BTreeMap<String, BTreeMap<String, CostumeChoice>>;

/// The same choices with every Fluxer ID passed through `move_id`.
pub fn rehomed(choices: &CostumeChoices, move_id: impl Fn(&str) -> String) -> CostumeChoices {
    choices
        .iter()
        .map(|(effect, people)| {
            let people = people
                .iter()
                .map(|(id, choice)| (move_id(id), choice.clone()))
                .collect();
            (effect.clone(), people)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wear(name: &str) -> CostumeChoice {
        CostumeChoice {
            costume: Some(name.into()),
            skip: false,
        }
    }

    #[test]
    fn a_choice_names_one_costume_or_skips() {
        assert!(wear("frog").check().is_ok());
        let skip = CostumeChoice {
            costume: None,
            skip: true,
        };
        assert!(skip.check().is_ok());
        assert!(wear(" ").check().is_err());
        assert!(wear(&"x".repeat(65)).check().is_err());
        let both = CostumeChoice {
            skip: true,
            ..wear("frog")
        };
        assert!(both.check().is_err());
        let neither = CostumeChoice {
            costume: None,
            skip: false,
        };
        assert!(neither.check().is_err());
    }

    #[test]
    fn rehoming_moves_the_people_and_keeps_their_choices() {
        let mut choices = CostumeChoices::new();
        choices
            .entry("tomato".into())
            .or_default()
            .insert("1".into(), wear("frog"));
        let moved = rehomed(&choices, |id| format!("{id}@old.org"));
        assert_eq!(moved["tomato"]["1@old.org"], wear("frog"));
    }

    #[test]
    fn the_file_form_is_small() {
        let json = serde_json::to_string(&wear("frog")).unwrap_or_default();
        assert_eq!(json, r#"{"costume":"frog"}"#);
    }
}
