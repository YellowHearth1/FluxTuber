//! «Перевірити цей комп'ютер»: what works here for streaming, and a report to copy.

use iced::Element;
use iced::widget::column;

use crate::app::checkup::{Line, lines};
use crate::app::{App, CheckupMsg, Message};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Tone};

fn mark(tone: Tone) -> &'static str {
    match tone {
        Tone::Good => "✓",
        Tone::Wait => "!",
        Tone::Bad => "✗",
        Tone::Quiet => "·",
    }
}

fn shown<'a>(l: &Line, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    column![
        widgets::status(format!("{} {}", mark(l.tone), l.what), l.tone, c),
        widgets::muted(l.text.clone(), c),
    ]
    .spacing(size::XS)
    .into()
}

/// The checkup's card on the settings page.
pub(super) fn card(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let state = &app.checkup;
    let run = (!state.running).then_some(Message::Checkup(CheckupMsg::Run));
    let label = if state.running {
        t!("pc-running")
    } else if state.found.is_some() {
        t!("pc-again")
    } else {
        t!("pc-run")
    };
    let mut body = column![
        widgets::heading(t!("pc-heading")),
        widgets::muted(t!("pc-hint"), c),
        widgets::secondary(label, run, c),
    ]
    .spacing(size::S);
    if let Some(found) = &state.found {
        for l in lines(found, app.data.as_ref()) {
            body = body.push(shown(&l, app));
        }
        body = body.push(widgets::secondary(
            t!("pc-copy"),
            Some(Message::Checkup(CheckupMsg::Copy)),
            c,
        ));
        body = body.push(widgets::muted(t!("pc-copy-hint"), c));
    }
    widgets::card(body, c)
}
