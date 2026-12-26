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

    /// Takes the costume off one person now.
    pub async fn take_off_costume(self, person: String) -> Result<(), ApiError> {
        let path = format!("/api/people/{person}/costume/off");
        self.post::<serde_json::Value>(&path, serde_json::Value::Null)
            .await
            .map(|_| ())
    }

    /// Puts on the person's next avatar to switch to, round their list.
    pub async fn next_avatar(self, person: String) -> Result<(), ApiError> {
        let url = format!("{}/api/people/{person}/avatar/next", self.base);
        let reply = self.http.post(url).json(&json!({})).send().await;
        Self::reply::<serde_json::Value>(reply).await.map(|_| ())
    }

    /// One step round a person's expressions.
    pub async fn next_expression(self, person: String) -> Result<(), ApiError> {
        let url = format!("{}/api/people/{person}/expression/next", self.base);
        let reply = self.http.post(url).json(&json!({})).send().await;
        Self::reply::<serde_json::Value>(reply).await.map(|_| ())
    }

    /// One step round a group of a person's toggles.
    pub async fn next_in_group(self, person: String, group: String) -> Result<(), ApiError> {
        // Group names follow toggle names: `a-z`, `0-9`, `-` and `_`.
        let url = format!("{}/api/people/{person}/groups/{group}/next", self.base);
        let reply = self.http.post(url).json(&json!({})).send().await;
        Self::reply::<serde_json::Value>(reply).await.map(|_| ())
    }

    /// The microphone that speaks for a person: `hold` for push-to-talk, or `flip` to switch
    /// it off and on.
    pub async fn mic(self, person: String, hold: Option<bool>, flip: bool) -> Result<(), ApiError> {
        let url = format!("{}/api/people/{person}/mic", self.base);
        let body = match hold {
            Some(hold) => json!({ "hold": hold }),
            None if flip => json!({ "mute": "flip" }),
            None => json!({}),
        };
        Self::no_content(self.http.post(url).json(&body).send().await).await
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

/// What the `#` lines of [`commands`] call the commands that are not one expression or toggle.
pub struct CommandNames<'a> {
    /// Clears the expression.
    pub as_drawn: &'a str,
    /// Steps round the expressions with one button.
    pub next_expression: &'a str,
    /// Steps round a group of toggles with one button; the group's name follows it.
    pub next_in_group: &'a str,
    /// Puts on the person's next avatar to switch to.
    pub next_avatar: &'a str,
    /// Switches the microphone page's microphone off and on.
    pub mic_flip: &'a str,
    /// Push-to-talk: the key goes down, and comes up.
    pub mic_hold: &'a str,
    pub mic_release: &'a str,
}

/// Ready `curl` commands that switch one person's expressions and toggles, for hotkeys or a
/// Stream Deck (docs/guide/control.md); every command has a `#` line with what it does above
/// it. With two expressions or more, and for every group of toggles, a command that steps
/// round them suits a single button; with avatars to switch between (`wardrobe`), one puts on
/// the next. The microphone page's switch and push-to-talk come last.
pub fn commands(
    base: &str,
    person: &str,
    expressions: &[Look],
    toggles: &[ToggleLook],
    wardrobe: bool,
    names: &CommandNames<'_>,
) -> String {
    const JSON: &str = "-H 'Content-Type: application/json'";
    let label = |name: &str, label: &Option<String>| label.clone().unwrap_or_else(|| name.into());
    let expression = |body: &str| {
        format!("curl -s -X PUT {JSON} -d '{body}' {base}/api/people/{person}/expression\n")
    };
    let step = |what: &str, route: &str| {
        format!("# {what}\ncurl -s -X POST {JSON} -d '{{}}' {base}/api/people/{person}/{route}\n")
    };
    let mut out = String::new();
    if !expressions.is_empty() {
        out += &format!("# {}\n", names.as_drawn);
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
    if expressions.len() > 1 {
        out += &step(names.next_expression, "expression/next");
    }
    let groups: BTreeSet<&str> = toggles.iter().filter_map(|t| t.group.as_deref()).collect();
    for g in groups {
        out += &step(
            &format!("{}: {g}", names.next_in_group),
            &format!("groups/{g}/next"),
        );
    }
    if wardrobe {
        out += &step(names.next_avatar, "avatar/next");
    }
    let mic = |what: &str, body: &str| {
        format!("# {what}\ncurl -s -X POST {JSON} -d '{body}' {base}/api/people/{person}/mic\n")
    };
    out += &mic(names.mic_flip, r#"{"mute":"flip"}"#);
    out += &mic(names.mic_hold, r#"{"hold":true}"#);
    out += &mic(names.mic_release, r#"{"hold":false}"#);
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
            false,
            &NAMES,
        );
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 12, "{text}");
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
        assert!(
            lines[7].ends_with(r#"-d '{"mute":"flip"}' http://127.0.0.1:7878/api/people/42/mic"#)
        );
        assert!(
            lines[9].contains(r#"'{"hold":true}'"#) && lines[11].contains(r#"'{"hold":false}'"#)
        );
        let bare = commands("http://x", "1", &[], &[], false, &NAMES);
        assert_eq!(bare.lines().count(), 6, "only the microphone's: {bare}");
    }

    const NAMES: CommandNames<'static> = CommandNames {
        as_drawn: "як намальовано",
        next_expression: "наступний вираз",
        next_in_group: "наступний у групі",
        next_avatar: "наступний аватар",
        mic_flip: "мікрофон",
        mic_hold: "говорити",
        mic_release: "мовчати",
    };

    #[test]
    fn one_button_commands_step_round_expressions_and_groups() {
        let look = |name: &str| Look {
            name: name.into(),
            label: None,
        };
        let hat = |name: &str, group: Option<&str>| ToggleLook {
            name: name.into(),
            label: None,
            on: false,
            group: group.map(str::to_owned),
        };
        let toggles = [
            hat("cap", Some("hats")),
            hat("glasses", None),
            hat("crown", Some("hats")),
        ];
        let text = commands(
            "http://h",
            "42",
            &[look("a"), look("b")],
            &toggles,
            true,
            &NAMES,
        );
        let lines: Vec<&str> = text.lines().collect();
        let n = lines.len() - 8;
        assert_eq!(lines[n], "# наступний аватар");
        assert!(lines[n + 1].ends_with(" http://h/api/people/42/avatar/next"));
        assert_eq!(lines[n - 4], "# наступний вираз");
        assert!(lines[n - 3].ends_with(" http://h/api/people/42/expression/next"));
        assert_eq!(
            lines[n - 2],
            "# наступний у групі: hats",
            "one line per group"
        );
        assert!(lines[n - 1].ends_with(" http://h/api/people/42/groups/hats/next"));
        let one = commands("http://h", "42", &[look("a")], &[], false, &NAMES);
        assert!(!one.contains("/next"), "one expression needs no round");
    }
}
