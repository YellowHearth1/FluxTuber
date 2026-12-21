//! Switching an avatar's expression and toggles on the server (docs/FORMAT.md "Expressions
//! and toggles"); the overlays change at once.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::json;

use super::{ApiError, Client};

/// An expression as the server lists it with the avatars.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Look {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
}

/// A toggle as the server lists it with the avatars.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ToggleLook {
    pub name: String,
    #[serde(default)]
    pub label: Option<String>,
    /// On when the avatar first appears.
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub group: Option<String>,
}

/// What one avatar shows now; missing toggles mean "as the file starts them".
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Mood {
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub toggles: Option<BTreeSet<String>>,
}

impl Mood {
    /// Whether a toggle is on now.
    pub fn is_on(&self, toggle: &ToggleLook) -> bool {
        match &self.toggles {
            Some(on) => on.contains(&toggle.name),
            None => toggle.on,
        }
    }
}

impl Client {
    /// Switches a person's avatar to an expression, or back to as drawn with `None`.
    pub async fn set_expression(
        self,
        person: String,
        expression: Option<String>,
    ) -> Result<(), ApiError> {
        // Fluxer IDs hold only letters, digits, `-`, `@` and dots.
        let url = format!("{}/api/people/{person}/expression", self.base);
        let reply = self
            .http
            .put(url)
            .json(&json!({ "expression": expression }))
            .send()
            .await;
        Self::reply::<serde_json::Value>(reply).await.map(|_| ())
    }

    /// Switches one of a person's toggles on or off.
    pub async fn set_toggle(
        self,
        person: String,
        toggle: String,
        on: bool,
    ) -> Result<(), ApiError> {
        // Toggle names hold only `a-z`, `0-9`, `-` and `_`, checked by the avatar format.
        let url = format!("{}/api/people/{person}/toggles/{toggle}", self.base);
        let reply = self.http.post(url).json(&json!({ "on": on })).send().await;
        Self::reply::<serde_json::Value>(reply).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_follow_the_file_until_switched() {
        let crown = ToggleLook {
            name: "crown".into(),
            label: None,
            on: true,
            group: None,
        };
        let plain: Mood = serde_json::from_str("{}").expect("plain");
        assert!(plain.is_on(&crown), "as the file starts it");
        let switched: Mood =
            serde_json::from_str(r#"{"expression":"sad","toggles":["cap"]}"#).expect("mood");
        assert!(!switched.is_on(&crown));
        assert_eq!(switched.expression.as_deref(), Some("sad"));
    }
}
