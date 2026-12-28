//! The avatar's expressions and toggles on the board, and putting a part back where it usually
//! is in the shown expression.

use iced::Element;
use iced::widget::column;

use super::{choices, msg};
use crate::app::{Arrange, ArrangeMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// The avatar's expressions and toggles as buttons, to see them on the board; empty when the
/// file has neither.
pub(super) fn choices_for<'a>(a: &Arrange, c: Colors) -> Element<'a, Message> {
    let (expressions, toggles) = a.moods();
    if expressions.is_empty() && toggles.is_empty() {
        return column![].into();
    }
    let shown = |name: &str, label: Option<&String>| {
        widgets::short(label.map_or(name, String::as_str), widgets::NAME_CHARS)
    };
    let mut items = vec![(
        t!("moods-as-drawn"),
        a.mood.is_none(),
        ArrangeMsg::Mood(None),
    )];
    items.extend(expressions.iter().map(|e| {
        (
            shown(&e.name, e.label.as_ref()),
            a.mood.as_deref() == Some(e.name.as_str()),
            ArrangeMsg::Mood(Some(e.name.clone())),
        )
    }));
    let on = a.toggles_on();
    let toggle_items = toggles
        .iter()
        .map(|t| {
            (
                shown(&t.name, t.label.as_ref()),
                on.contains(&t.name),
                ArrangeMsg::MoodToggle(t.name.clone()),
            )
        })
        .collect();
    let mut out = column![
        widgets::muted(t!("arrange-moods-hint"), c),
        choices(items, c),
        choices(toggle_items, c),
    ]
    .spacing(size::XS);
    // In an expression a part chosen and moved there can go back to its usual place.
    if let Some(id) = a.chosen.as_deref()
        && a.mood_move(id).is_some()
    {
        out = out.push(widgets::secondary(
            t!("arrange-mood-move-clear"),
            Some(msg(ArrangeMsg::MoodMoveClear)),
            c,
        ));
    }
    out.into()
}
