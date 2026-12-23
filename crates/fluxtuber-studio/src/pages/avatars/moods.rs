//! Per person on the Avatars page: the avatar's expression and toggles, switched at once on
//! every OBS scene (docs/FORMAT.md "Expressions and toggles"). Shown only for avatars that
//! have any.

use std::fmt;

use iced::Element;
use iced::widget::{checkbox, column, pick_list};

use crate::api::{Avatar, Look, Mood, Participant};
use crate::app::{Message, RosterMsg};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// One answer in the expression list: the avatar as drawn, or one of its expressions.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pick {
    name: Option<String>,
    shown: String,
}

impl fmt::Display for Pick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&widgets::short(&self.shown, widgets::NAME_CHARS))
    }
}

/// The name a person sees: the label when the file has one, else the short name.
fn shown(name: &str, label: Option<&String>) -> String {
    label.cloned().unwrap_or_else(|| name.to_owned())
}

fn picks(expressions: &[Look]) -> Vec<Pick> {
    std::iter::once(Pick {
        name: None,
        shown: t!("moods-as-drawn"),
    })
    .chain(expressions.iter().map(|e| Pick {
        name: Some(e.name.clone()),
        shown: shown(&e.name, e.label.as_ref()),
    }))
    .collect()
}

pub fn view<'a>(
    p: &Participant,
    avatar: &Avatar,
    mood: &Mood,
    base: &str,
    c: Colors,
) -> Option<Element<'a, Message>> {
    if avatar.expressions.is_empty() && avatar.toggles.is_empty() {
        return None;
    }
    let mut part = column![
        widgets::body(t!("moods-title")),
        widgets::muted(t!("moods-hint"), c)
    ]
    .spacing(size::XS);
    if !avatar.expressions.is_empty() {
        let options = picks(&avatar.expressions);
        let selected = options.iter().find(|o| o.name == mood.expression).cloned();
        let person = p.fluxer_user_id.clone();
        part = part.push(
            column![
                widgets::muted(t!("moods-expression"), c),
                pick_list(options, selected, move |pick: Pick| {
                    Message::Roster(RosterMsg::Expression(person.clone(), pick.name))
                })
                .padding(size::S),
            ]
            .spacing(size::XS),
        );
    }
    for toggle in &avatar.toggles {
        let (person, name) = (p.fluxer_user_id.clone(), toggle.name.clone());
        part = part.push(
            checkbox(mood.is_on(toggle))
                .label(shown(&toggle.name, toggle.label.as_ref()))
                .on_toggle(move |on| {
                    Message::Roster(RosterMsg::Toggle(person.clone(), name.clone(), on))
                }),
        );
    }
    let commands = crate::api::mood_commands(
        base,
        &p.fluxer_user_id,
        &avatar.expressions,
        &avatar.toggles,
        &crate::api::CommandNames {
            as_drawn: &t!("moods-as-drawn"),
            next_expression: &t!("moods-next-expression"),
            next_in_group: &t!("moods-next-in-group"),
        },
    );
    part = part.push(widgets::secondary(
        t!("moods-copy-commands"),
        Some(Message::CopyText(commands)),
        c,
    ));
    Some(part.into())
}
