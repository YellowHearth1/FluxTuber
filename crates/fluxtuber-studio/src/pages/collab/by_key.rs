//! «Зв'язок за ключем»: how a collab by key, with no domain, finds the other room: straight from
//! one computer to the other, or through a relay that passes on what it can not read.

use iced::widget::{Column, container, row};
use iced::{Alignment, Element, Length};

use crate::api::{CollabView, P2pMode};
use crate::app::{App, CollabMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

fn msg(m: CollabMsg) -> Message {
    Message::Collab(m)
}

fn mode_name(mode: P2pMode) -> String {
    match mode {
        P2pMode::Public => t!("p2p-mode-public"),
        P2pMode::Own => t!("p2p-mode-own"),
        P2pMode::Direct => t!("p2p-mode-direct"),
        P2pMode::Off => t!("p2p-mode-off"),
    }
}

fn mode_hint(mode: P2pMode) -> String {
    match mode {
        P2pMode::Public => t!("p2p-mode-public-hint"),
        P2pMode::Own => t!("p2p-mode-own-hint"),
        P2pMode::Direct => t!("p2p-mode-direct-hint"),
        P2pMode::Off => t!("p2p-mode-off-hint"),
    }
}

/// How it stands now, in words.
fn status_line(view: &CollabView) -> (String, Tone) {
    let status = &view.p2p.status;
    if view.p2p.settings.mode == P2pMode::Off {
        return (t!("p2p-off"), Tone::Wait);
    }
    if !status.running {
        return (t!("p2p-idle"), Tone::Wait);
    }
    match (&status.relay, status.relay_connected) {
        (Some(_), true) => (t!("p2p-running-relay"), Tone::Good),
        (Some(_), false) => (t!("p2p-running-relay-wait"), Tone::Wait),
        (None, _) => (t!("p2p-running-direct"), Tone::Good),
    }
}

pub fn section<'a>(app: &'a App, view: &CollabView, c: Colors) -> Element<'a, Message> {
    let editing = app.collab.p2p.is_some();
    let (settings, hints) = app.collab.p2p.clone().unwrap_or_else(|| {
        let saved = view.p2p.settings.clone();
        let hints = saved.hints.join(", ");
        (saved, hints)
    });
    let (line, tone) = status_line(view);
    let mut col = Column::new()
        .spacing(size::S)
        .push(widgets::body(t!("p2p-title")))
        .push(widgets::muted(t!("p2p-intro"), c))
        .push(widgets::choose(
            t!("p2p-mode"),
            widgets::picks(&P2pMode::ALL, mode_name),
            settings.mode,
            |m| msg(CollabMsg::P2pMode(m)),
        ))
        .push(widgets::muted(mode_hint(settings.mode), c));
    if settings.mode == P2pMode::Own {
        col = col.push(widgets::field(
            t!("p2p-relay"),
            &settings.relay,
            |s| msg(CollabMsg::P2pRelay(s)),
            None,
            false,
        ));
    }
    if settings.mode != P2pMode::Off {
        col = col
            .push(widgets::field(
                t!("p2p-hints"),
                &hints,
                |s| msg(CollabMsg::P2pHints(s)),
                editing.then(|| msg(CollabMsg::SaveP2p)),
                false,
            ))
            .push(widgets::muted(
                t!("p2p-hints-hint", port = settings.port),
                c,
            ));
    }
    col = col
        .push(widgets::secondary(
            t!("p2p-save"),
            editing.then(|| msg(CollabMsg::SaveP2p)),
            c,
        ))
        .push(widgets::status(line, tone, c));
    if let Some(id) = &view.p2p.status.id {
        let short: String = id.chars().take(16).collect();
        col = col.push(
            row![
                container(widgets::muted(t!("p2p-id", id = short), c)).width(Length::Fill),
                widgets::secondary(t!("p2p-id-copy"), Some(msg(CollabMsg::CopyP2pId)), c),
            ]
            .spacing(size::S)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}
