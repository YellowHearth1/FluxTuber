//! «Пульт»: tiles that switch a person's expression, toggles and avatar, take a costume off,
//! work the microphone and play effects, each with a key combination the streamer chooses.
//! The combinations work while the FluxTuber window is in front; the commands on the Avatars
//! page cover the desktop's own hotkeys (docs/guide/control.md).

use serde::{Deserialize, Serialize};

use crate::api::{Avatar, EffectSummary};

/// Most key combinations kept; more than anyone sets by hand.
pub const MAX_BINDINGS: usize = 200;

/// What one tile does to the person the pult shows.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "do", content = "name", rename_all = "snake_case")]
pub enum Action {
    /// The avatar as drawn, with no expression.
    AsDrawn,
    /// One expression.
    Expression(String),
    /// One toggle on or off.
    Toggle(String),
    /// One step round the expressions.
    NextExpression,
    /// One step round a group of toggles.
    NextInGroup(String),
    /// The next avatar on the person's list to switch between.
    NextAvatar,
    /// Takes a «поки не зніму» costume off.
    TakeOff,
    /// The microphone off or on again.
    MicFlip,
    /// Talks only while the key or the tile is held, when push-to-talk is on.
    MicHold,
    /// Plays one effect on the person.
    Effect(String),
    /// Stops every effect on stream.
    StopEffects,
}

/// The keys of one combination. The key is kept by its place on the keyboard, as the
/// keyboard reports it (`KeyQ`, `Digit1`, `F5`), so a combination works in any layout.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Combo {
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub logo: bool,
}

/// A key combination and what it does to whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    /// Fluxer ID of the person it acts on.
    pub person: String,
    pub action: Action,
    pub combo: Combo,
}

impl Combo {
    /// The combination for a pressed key, or `None` for a key the pult does not take: a
    /// modifier on its own, a key the keyboard can not name, or one the window already uses
    /// (Escape, Ctrl+Z and Ctrl+Shift+Z).
    pub fn of(
        physical: &iced::keyboard::key::Physical,
        m: iced::keyboard::Modifiers,
    ) -> Option<Self> {
        let iced::keyboard::key::Physical::Code(code) = physical else {
            return None;
        };
        let combo = Self {
            key: format!("{code:?}"),
            ctrl: m.control(),
            shift: m.shift(),
            alt: m.alt(),
            logo: m.logo(),
        };
        combo.usable().then_some(combo)
    }

    fn usable(&self) -> bool {
        const MODIFIERS: [&str; 6] = ["Control", "Shift", "Alt", "Super", "Meta", "Hyper"];
        let modifier = MODIFIERS.iter().any(|m| self.key.starts_with(m));
        let window_own = self.key == "Escape" || (self.key == "KeyZ" && self.ctrl);
        !modifier && !window_own && !self.key.is_empty() && self.key.len() <= 32
    }

    /// The same key, whatever else is held: what a let-go key is matched by.
    pub fn same_key(&self, key: &str) -> bool {
        self.key == key
    }

    /// The combination as a person reads it: `Ctrl+Shift+1`.
    pub fn label(&self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
            (self.logo, "Super"),
        ] {
            if on {
                out += name;
                out += "+";
            }
        }
        out + &key_label(&self.key)
    }
}

/// A key's name without the keyboard's prefixes: `KeyQ` is `Q`, `Numpad1` is `Num 1`.
fn key_label(key: &str) -> String {
    if let Some(named) = crate::controllers::label(key) {
        return named;
    }
    if let Some(rest) = key.strip_prefix("Key") {
        return rest.to_owned();
    }
    if let Some(rest) = key.strip_prefix("Digit") {
        return rest.to_owned();
    }
    if let Some(rest) = key.strip_prefix("Numpad") {
        return format!("Num {rest}");
    }
    match key {
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        other => other.to_owned(),
    }
}

/// The streamer's combinations and how to change them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Keys(pub Vec<Binding>);

impl Keys {
    /// What a pressed combination does, if anything.
    pub fn find(&self, combo: &Combo) -> Option<&Binding> {
        self.0.iter().find(|b| &b.combo == combo)
    }

    /// The combination of one tile.
    pub fn of(&self, person: &str, action: &Action) -> Option<&Combo> {
        self.0
            .iter()
            .find(|b| b.person == person && &b.action == action)
            .map(|b| &b.combo)
    }

    /// Gives a tile this combination. A combination does one thing, so a tile that had it
    /// loses it; that tile is returned so the window can say so.
    pub fn set(&mut self, person: &str, action: Action, combo: Combo) -> Option<Binding> {
        let taken = self
            .0
            .iter()
            .position(|b| b.combo == combo && !(b.person == person && b.action == action))
            .map(|i| self.0.remove(i));
        self.forget(person, &action);
        if self.0.len() < MAX_BINDINGS {
            self.0.push(Binding {
                person: person.to_owned(),
                action,
                combo,
            });
        }
        taken
    }

    /// Takes a tile's combination away.
    pub fn forget(&mut self, person: &str, action: &Action) {
        self.0
            .retain(|b| !(b.person == person && &b.action == action));
    }

    /// Gives the number keys to a person's looks the way PNGTuber Plus gives them to its
    /// costumes: 1 is the avatar as drawn, 2 to 9 and then 0 are the expressions in their
    /// order. Combinations the keys had before move here. Returns how many keys were given.
    pub fn number_keys(&mut self, person: &str, expressions: &[String]) -> usize {
        const DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
        let looks = std::iter::once(Action::AsDrawn)
            .chain(expressions.iter().cloned().map(Action::Expression))
            .take(DIGITS.len());
        let mut given = 0;
        for (digit, action) in DIGITS.iter().zip(looks) {
            let combo = Combo {
                key: format!("Digit{digit}"),
                ctrl: false,
                shift: false,
                alt: false,
                logo: false,
            };
            self.set(person, action, combo);
            given += 1;
        }
        given
    }

    /// Bindings held down now for the let-go key: push-to-talk lets go when the key does,
    /// whatever modifier came up first.
    pub fn held_by<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a Binding> + 'a {
        self.0
            .iter()
            .filter(move |b| b.action == Action::MicHold && b.combo.same_key(key))
    }
}

/// One tile on the pult.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    pub action: Action,
    /// The name the file or the effect gives, for expressions, toggles, groups and effects.
    pub name: Option<String>,
}

/// Which tiles a person gets, in the order they show: looks first, then the avatar, the
/// microphone, and the effects.
pub fn tiles(
    avatar: Option<&Avatar>,
    wardrobe: bool,
    effects: &[EffectSummary],
    lang: &str,
) -> Vec<Tile> {
    let tile = |action, name: Option<String>| Tile { action, name };
    let shown = |name: &str, label: &Option<String>| label.clone().unwrap_or_else(|| name.into());
    let mut out = Vec::new();
    if let Some(a) = avatar {
        if !a.expressions.is_empty() {
            out.push(tile(Action::AsDrawn, None));
        }
        for e in &a.expressions {
            out.push(tile(
                Action::Expression(e.name.clone()),
                Some(shown(&e.name, &e.label)),
            ));
        }
        if a.expressions.len() > 1 {
            out.push(tile(Action::NextExpression, None));
        }
        for t in &a.toggles {
            out.push(tile(
                Action::Toggle(t.name.clone()),
                Some(shown(&t.name, &t.label)),
            ));
        }
        let mut groups: Vec<&str> = a
            .toggles
            .iter()
            .filter_map(|t| t.group.as_deref())
            .collect();
        groups.sort_unstable();
        groups.dedup();
        for g in groups {
            out.push(tile(Action::NextInGroup(g.to_owned()), Some(g.to_owned())));
        }
    }
    if wardrobe {
        out.push(tile(Action::NextAvatar, None));
    }
    out.push(tile(Action::TakeOff, None));
    out.push(tile(Action::MicFlip, None));
    out.push(tile(Action::MicHold, None));
    for e in effects {
        out.push(tile(
            Action::Effect(e.id.clone()),
            Some(e.name.get(lang).to_owned()),
        ));
    }
    out.push(tile(Action::StopEffects, None));
    out
}

/// A ready `curl` command for one tile, for a desktop's own hotkeys where the program can not
/// hear keys outside its window (Wayland). Push-to-talk gives two: one for the key going down,
/// one for it coming up, each under a `#` line with the words in `hold`.
pub fn command(base: &str, person: &str, action: &Action, hold: (&str, &str)) -> String {
    const JSON: &str = "-H 'Content-Type: application/json'";
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let post =
        |route: &str, body: &str| format!("curl -s -X POST {JSON} -d '{body}' {base}{route}");
    let people = format!("/api/people/{person}");
    match action {
        Action::AsDrawn => {
            format!("curl -s -X PUT {JSON} -d '{{\"expression\":null}}' {base}{people}/expression")
        }
        Action::Expression(name) => format!(
            "curl -s -X PUT {JSON} -d '{{\"expression\":{}}}' {base}{people}/expression",
            quoted(name)
        ),
        Action::Toggle(name) => post(&format!("{people}/toggles/{name}"), "{}"),
        Action::NextExpression => post(&format!("{people}/expression/next"), "{}"),
        Action::NextInGroup(group) => post(&format!("{people}/groups/{group}/next"), "{}"),
        Action::NextAvatar => post(&format!("{people}/avatar/next"), "{}"),
        Action::TakeOff => post(&format!("{people}/costume/off"), "{}"),
        Action::MicFlip => post(&format!("{people}/mic"), r#"{"mute":"flip"}"#),
        Action::MicHold => format!(
            "# {}\n{}\n# {}\n{}",
            hold.0,
            post(&format!("{people}/mic"), r#"{"hold":true}"#),
            hold.1,
            post(&format!("{people}/mic"), r#"{"hold":false}"#)
        ),
        Action::Effect(id) => post(
            "/api/effects",
            &format!(
                "{{\"effect\":{},\"fluxer_user_id\":{}}}",
                quoted(id),
                quoted(person)
            ),
        ),
        Action::StopEffects => post("/api/effects/stop", "{}"),
    }
}

#[cfg(test)]
mod tests;
