//! «Кімната друга»: this FluxTuber joins a friend's room, so the friend's stream hears when the
//! streamer talks into the microphone in the program.

use iced::widget::{Column, row, text_input};
use iced::{Alignment, Element, Length};

use crate::api::JoinState;
use crate::app::{App, JoinMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

fn msg(m: JoinMsg) -> Message {
    Message::Join(m)
}

/// Why the link stopped, in words.
fn failed(error: &str) -> String {
    match error {
        "denied" => t!("join-failed-denied"),
        "expired" => t!("join-failed-expired"),
        "revoked" => t!("join-failed-revoked"),
        "banned" => t!("join-failed-banned"),
        "outside" | "waiting" => t!("join-failed-outside"),
        "mics_off" => t!("join-failed-mics-off"),
        _ => t!("join-failed-other"),
    }
}

/// The field for a link and the button.
fn ask<'a>(app: &'a App, c: Colors) -> Element<'a, Message> {
    let link = app.join.link.trim();
    let ready = !link.is_empty();
    row![
        text_input(&t!("join-link-hint"), &app.join.link)
            .on_input(|s| msg(JoinMsg::Link(s)))
            .on_submit_maybe(ready.then(|| msg(JoinMsg::Join)))
            .padding(size::S)
            .width(Length::Fill),
        widgets::primary(t!("join-button"), ready.then(|| msg(JoinMsg::Join)), c),
    ]
    .spacing(size::S)
    .align_y(Alignment::Center)
    .into()
}

pub fn card(app: &App, c: Colors) -> Element<'_, Message> {
    let view = app.join_view();
    let room = view.room.clone().unwrap_or_default();
    let mic_on = app
        .data
        .as_ref()
        .is_some_and(|d| d.local_mic.settings.enabled);
    let mut col = Column::new()
        .spacing(size::S)
        .push(widgets::heading(t!("join-title")))
        .push(widgets::muted(t!("join-intro"), c))
        .push(widgets::muted(t!("join-no-door"), c));
    match &view.state {
        JoinState::Off => col = col.push(ask(app, c)),
        JoinState::Pairing { code, .. } => {
            col = col
                .push(widgets::status(
                    t!("join-pairing", room = room),
                    Tone::Wait,
                    c,
                ))
                .push(widgets::title(code.clone()))
                .push(widgets::body(t!("join-pairing-hint")))
                .push(
                    row![
                        widgets::secondary(t!("join-open-page"), Some(msg(JoinMsg::OpenPage)), c),
                        widgets::secondary(t!("join-cancel"), Some(msg(JoinMsg::Leave)), c),
                    ]
                    .spacing(size::S),
                );
        }
        JoinState::Connecting | JoinState::Connected => {
            let (line, tone) = if view.state == JoinState::Connected {
                (t!("join-connected", room = room), Tone::Good)
            } else {
                (t!("join-connecting", room = room), Tone::Wait)
            };
            col = col.push(widgets::status(line, tone, c));
            if !mic_on {
                col = col
                    .push(widgets::body(t!("join-mic-off")))
                    .push(widgets::secondary(
                        t!("join-mic-open"),
                        Some(Message::Go(super::Page::Mic)),
                        c,
                    ));
            }
            col = col.push(widgets::danger(
                t!("join-leave"),
                Some(msg(JoinMsg::Leave)),
                c,
            ));
        }
        JoinState::Failed { error } => {
            col = col
                .push(widgets::status(failed(error), Tone::Bad, c))
                .push(ask(app, c));
        }
    }
    widgets::card(col, c)
}
