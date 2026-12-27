//! «Колаб з іншою кімнатою»: linking this FluxTuber with another host's, so both streams can
//! show each other's people. Both hosts say yes, and either can break the link.

use iced::widget::{Column, checkbox, row, text_input};
use iced::{Alignment, Element, Length};

mod by_key;

use crate::api::{CollabView, LinkView, P2pMode};
use crate::app::{App, CollabMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

fn msg(m: CollabMsg) -> Message {
    Message::Collab(m)
}

/// How a link stands, in words.
fn state_line(link: &LinkView) -> (String, Tone) {
    if !link.approved {
        return (t!("collab-asks"), Tone::Wait);
    }
    if link.connected {
        return (t!("collab-connected"), Tone::Good);
    }
    match link.error.as_deref() {
        Some("waiting") => (t!("collab-waiting"), Tone::Wait),
        Some("broken") => (t!("collab-broken"), Tone::Bad),
        Some("unknown" | "wrong_key" | "bad_hello") => (t!("collab-refused"), Tone::Bad),
        Some("p2p_off") => (t!("collab-p2p-off"), Tone::Bad),
        Some(_) => (t!("collab-unreachable"), Tone::Wait),
        None => (t!("collab-connecting"), Tone::Wait),
    }
}

fn link_row<'a>(link: &LinkView, c: Colors) -> Element<'a, Message> {
    let (line, tone) = state_line(link);
    let name = if link.name.is_empty() {
        widgets::short(&link.address, widgets::NAME_CHARS)
    } else {
        widgets::short(&link.name, widgets::NAME_CHARS)
    };
    let mut buttons = Vec::new();
    if !link.approved {
        buttons.push(widgets::primary(
            t!("collab-accept"),
            Some(msg(CollabMsg::Approve(link.key.clone()))),
            c,
        ));
    }
    let leave = if link.approved {
        t!("collab-break")
    } else {
        t!("collab-refuse")
    };
    buttons.push(widgets::danger(
        leave,
        Some(msg(CollabMsg::Break(link.key.clone()))),
        c,
    ));
    row![
        Column::new()
            .push(widgets::body(name))
            .push(widgets::muted(
                t!("collab-fingerprint", print = link.fingerprint.clone()),
                c
            ))
            .push(widgets::status(line, tone, c))
            .push(
                (!link.people.is_empty()).then(|| {
                    widgets::muted(t!("collab-shows", names = link.people.join(", ")), c)
                })
            )
            .push(link.approved.then(|| {
                let key = link.key.clone();
                checkbox(link.effects)
                    .label(t!("collab-effects"))
                    .on_toggle(move |on| msg(CollabMsg::Effects(key.clone(), on)))
            }))
            .width(Length::Fill),
        widgets::actions(buttons),
    ]
    .spacing(size::M)
    .align_y(Alignment::Center)
    .into()
}

/// This room's name and fingerprint, and the link for another host.
fn own<'a>(app: &'a App, view: &CollabView, c: Colors) -> Column<'a, Message> {
    let typed = app.collab.name.clone();
    let shown = typed.clone().unwrap_or_else(|| view.chosen_name.clone());
    let mut col = Column::new()
        .spacing(size::S)
        .push(widgets::muted(t!("collab-name"), c))
        .push(
            row![
                text_input(&view.name, &shown)
                    .on_input(|s| msg(CollabMsg::Name(s)))
                    .on_submit(msg(CollabMsg::SaveName))
                    .padding(size::S)
                    .width(Length::Fill),
                widgets::secondary(
                    t!("collab-name-save"),
                    typed.is_some().then(|| msg(CollabMsg::SaveName)),
                    c
                ),
            ]
            .spacing(size::S)
            .align_y(Alignment::Center),
        )
        .push(widgets::muted(
            t!("collab-own-fingerprint", print = view.fingerprint.clone()),
            c,
        ));
    let by_key = view.p2p.settings.mode != P2pMode::Off;
    let mut buttons = Vec::new();
    if view.door {
        buttons.push(widgets::secondary(
            t!("collab-make"),
            Some(msg(CollabMsg::MakeLink(false))),
            c,
        ));
    }
    buttons.push(widgets::secondary(
        t!("collab-make-key"),
        by_key.then(|| msg(CollabMsg::MakeLink(true))),
        c,
    ));
    if !view.door {
        col = col.push(widgets::muted(t!("collab-no-door"), c));
    }
    col = col.push(widgets::actions(buttons));
    if let Some(link) = &app.collab.made {
        col = col
            .push(widgets::status(
                if link.starts_with("ftj1.") {
                    t!("collab-made-key")
                } else {
                    t!("collab-made")
                },
                Tone::Good,
                c,
            ))
            .push(
                row![
                    text_input("", link).padding(size::S).size(size::TEXT_S),
                    widgets::secondary(t!("room-copy"), Some(msg(CollabMsg::CopyMade)), c),
                ]
                .spacing(size::S)
                .align_y(Alignment::Center),
            );
    }
    col
}

/// Pasting another host's link, then checking the room it leads to.
fn other<'a>(app: &'a App, c: Colors) -> Element<'a, Message> {
    if let Some((_, look)) = &app.collab.look {
        let name = if look.name.is_empty() {
            look.address.clone()
        } else {
            widgets::short(&look.name, widgets::NAME_CHARS)
        };
        return Column::new()
            .spacing(size::S)
            .push(widgets::body(if look.address.starts_with("iroh:") {
                t!("collab-look-key", name = name)
            } else {
                t!("collab-look", name = name, address = look.address.clone())
            }))
            .push(widgets::title(look.fingerprint.clone()))
            .push(widgets::muted(t!("collab-look-hint"), c))
            .push(
                row![
                    widgets::primary(t!("collab-join"), Some(msg(CollabMsg::Join)), c),
                    widgets::secondary(t!("join-cancel"), Some(msg(CollabMsg::CancelLook)), c),
                ]
                .spacing(size::S),
            )
            .into();
    }
    let ready = !app.collab.link.trim().is_empty();
    row![
        text_input(&t!("collab-link-hint"), &app.collab.link)
            .on_input(|s| msg(CollabMsg::Link(s)))
            .on_submit_maybe(ready.then(|| msg(CollabMsg::Look)))
            .padding(size::S)
            .width(Length::Fill),
        widgets::primary(
            t!("collab-look-button"),
            ready.then(|| msg(CollabMsg::Look)),
            c
        ),
    ]
    .spacing(size::S)
    .align_y(Alignment::Center)
    .into()
}

pub fn card(app: &App, c: Colors) -> Element<'_, Message> {
    let view = app.collab_view();
    let mut col = Column::new()
        .spacing(size::M)
        .push(widgets::heading(t!("collab-title")))
        .push(widgets::muted(t!("collab-intro"), c))
        .push(own(app, &view, c))
        .push(other(app, c));
    for link in &view.links {
        col = col.push(link_row(link, c));
    }
    col = col.push(by_key::section(app, &view, c));
    widgets::card(col, c)
}
