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

/// Ready `curl` commands that switch one person's expressions and toggles, for hotkeys or a
/// Stream Deck (docs/guide/control.md). `as_drawn` names the command that clears the
/// expression; every command has a `#` line with what it does above it.
pub fn commands(
    base: &str,
    person: &str,
    expressions: &[Look],
    toggles: &[ToggleLook],
    as_drawn: &str,
) -> String {
    const JSON: &str = "-H 'Content-Type: application/json'";
    let label = |name: &str, label: &Option<String>| label.clone().unwrap_or_else(|| name.into());
    let expression = |body: &str| {
        format!("curl -s -X PUT {JSON} -d '{body}' {base}/api/people/{person}/expression\n")
    };
    let mut out = String::new();
    if !expressions.is_empty() {
        out += &format!("# {as_drawn}\n");
        out += &expression(r#"{"expression":null}"#);
    }
    for e in expressions {
        out += &format!("# {}\n", label(&e.name, &e.label));
        out += &expression(&format!(r#"{{"expression":"{}"}}"#, e.name));
    }
    for t in toggles {
        out += &format!(
            "# {}\ncurl -s -X POST {JSON} -d '{{}}' {base}/api/people/{person}/toggles/{}\n",
            label(&t.name, &t.label),
            t.name
        );
    }
    out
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

    #[test]
    fn commands_cover_every_expression_and_toggle() {
        let looks = [Look {
            name: "sleepy".into(),
            label: Some("Сонний".into()),
        }];
        let toggles = [ToggleLook {
            name: "cap".into(),
            label: None,
            on: false,
            group: None,
        }];
        let text = commands(
            "http://127.0.0.1:7878",
            "42",
            &looks,
            &toggles,
            "як намальовано",
        );
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        assert_eq!(lines[0], "# як намальовано");
        assert!(lines[1].ends_with(
            r#"-d '{"expression":null}' http://127.0.0.1:7878/api/people/42/expression"#
        ));
        assert_eq!(lines[2], "# Сонний");
        assert!(lines[3].contains(r#"'{"expression":"sleepy"}'"#));
        assert_eq!(lines[4], "# cap");
        assert!(
            lines[5].starts_with("curl -s -X POST -H 'Content-Type: application/json' -d '{}'")
        );
        assert!(lines[5].ends_with("/api/people/42/toggles/cap"));
        assert!(commands("http://x", "1", &[], &[], "-").is_empty());
    }
}
