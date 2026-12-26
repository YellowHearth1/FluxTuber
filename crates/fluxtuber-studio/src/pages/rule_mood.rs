//! The part of the rule editor that changes the avatar's expression or a toggle, for a while
//! or for good. The names come from every avatar in the library, since one rule may reach
//! friends whose files differ.

use std::collections::BTreeMap;

use fluxtuber_redeems::MoodAction;
use iced::Element;
use iced::widget::column;

use crate::app::{App, Message, MoodKind, Open, RulesMsg, mood_name};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Pick, picks};

/// How long a change may stay, in seconds; 0 keeps it.
const DURATIONS: [u32; 8] = [0, 10, 30, 60, 300, 600, 1800, 3600];

fn msg(m: RulesMsg) -> Message {
    Message::Rules(m)
}

fn kind_name(kind: MoodKind) -> String {
    match kind {
        MoodKind::Nothing => t!("rule-mood-nothing"),
        MoodKind::Expression => t!("rule-mood-expression"),
        MoodKind::ToggleOn => t!("rule-mood-toggle-on"),
        MoodKind::ToggleOff => t!("rule-mood-toggle-off"),
        MoodKind::NextAvatar => t!("rule-mood-next-avatar"),
        MoodKind::TakeOff => t!("rule-mood-take-off"),
    }
}

fn duration_name(seconds: u32) -> String {
    match seconds {
        0 => t!("rule-mood-keep"),
        s if s < 60 => t!("rule-mood-seconds", count = s),
        3600 => t!("rule-mood-hour"),
        s => {
            let minutes: u32 = s / 60;
            t!("rule-mood-minutes", count = minutes)
        }
    }
}

/// Every expression or toggle name in the library, with the first label a file gives it.
fn names(app: &App, toggles: bool) -> Vec<Pick<String>> {
    let mut found: BTreeMap<String, Option<String>> = BTreeMap::new();
    for avatar in app.data.iter().flat_map(|d| &d.avatars) {
        let looks: Vec<(&String, &Option<String>)> = if toggles {
            avatar.toggles.iter().map(|t| (&t.name, &t.label)).collect()
        } else {
            avatar
                .expressions
                .iter()
                .map(|e| (&e.name, &e.label))
                .collect()
        };
        for (name, label) in looks {
            let entry = found.entry(name.clone()).or_default();
            if entry.is_none() {
                entry.clone_from(label);
            }
        }
    }
    found
        .into_iter()
        .map(|(name, label)| Pick {
            label: match label {
                Some(l) if l != name => format!("{l} ({name})"),
                _ => name.clone(),
            },
            value: name,
        })
        .collect()
}

pub fn view<'a>(open: &Open, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mood: Option<&MoodAction> = open.rule.mood.as_ref();
    let kind = MoodKind::of(mood);
    let mut part = column![widgets::choose(
        t!("rule-mood"),
        picks(&MoodKind::ALL, kind_name),
        kind,
        |k| msg(RulesMsg::MoodKind(k)),
    ),]
    .spacing(size::S);
    if kind == MoodKind::TakeOff {
        return part
            .push(widgets::muted(t!("rule-mood-take-off-hint"), c))
            .into();
    }
    if kind != MoodKind::NextAvatar {
        part = part.push(widgets::muted(t!("rule-mood-hint"), c));
    }
    let Some(mood) = mood else {
        return part.into();
    };
    if kind == MoodKind::NextAvatar {
        return part
            .push(widgets::muted(t!("rule-mood-next-avatar-hint"), c))
            .push(duration(mood))
            .into();
    }
    let mut options = names(app, kind != MoodKind::Expression);
    let current = mood_name(Some(mood)).to_owned();
    // A name saved earlier stays choosable after its avatar left the library.
    if !current.is_empty() && !options.iter().any(|p| p.value == current) {
        options.push(Pick {
            value: current.clone(),
            label: current.clone(),
        });
    }
    if options.is_empty() {
        part = part.push(widgets::muted(t!("rule-mood-none-known"), c));
    } else {
        part = part.push(widgets::choose(
            t!("rule-mood-name"),
            options,
            current,
            |n| msg(RulesMsg::MoodName(n)),
        ));
    }
    part.push(duration(mood)).into()
}

/// How long the change stays.
fn duration<'a>(mood: &MoodAction) -> Element<'a, Message> {
    widgets::choose(
        t!("rule-mood-for"),
        picks(&DURATIONS, duration_name),
        mood.seconds,
        |s| msg(RulesMsg::MoodSeconds(s)),
    )
}
