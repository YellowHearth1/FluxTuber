//! Rewards page: one card each for Twitch and SyrnykCast. Off: a short how-to, a field and
//! «Під'єднати». Pairing: the code and a button to the approve page. Connected: who, and
//! «Від'єднати».

use iced::widget::{column, text};
use iced::{Element, Font, font};

use crate::api::{Link, Platform};
use crate::app::{App, LinksMsg, Message};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Tone};

fn msg(m: LinksMsg) -> Message {
    Message::Links(m)
}

/// The two platforms differ only in their texts, field and messages.
struct Kind {
    name: &'static str,
    hint: String,
    field_label: String,
    typed: String,
    saved: Option<String>,
    on_input: fn(String) -> LinksMsg,
    connect: LinksMsg,
    disconnect: LinksMsg,
}

fn status<'a>(name: &str, link: &Link, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let name = name.to_owned();
    match link {
        Link::Connected { name: Some(who) } => widgets::status(
            t!(
                "link-on-as",
                platform = name,
                name = widgets::short(who, widgets::NAME_CHARS)
            ),
            Tone::Good,
            c,
        ),
        Link::Connected { name: None } => {
            widgets::status(t!("rewards-on", platform = name), Tone::Good, c)
        }
        Link::Connecting => {
            widgets::status(t!("rewards-connecting", platform = name), Tone::Wait, c)
        }
        Link::Pairing { .. } => widgets::status(t!("link-pairing", platform = name), Tone::Wait, c),
        Link::NeedsSetup { reason } => widgets::status(
            t!("link-needs-setup", platform = name, why = why(reason)),
            Tone::Bad,
            c,
        ),
        Link::Off => widgets::status(t!("rewards-off", platform = name), Tone::Quiet, c),
    }
}

/// Plain words for the server's reason codes; an unknown code is shown as it is.
fn why(reason: &str) -> String {
    match reason {
        "denied" => t!("link-why-denied"),
        "expired" => t!("link-why-expired"),
        "token_refused" | "sign_in_again" => t!("link-why-sign-in"),
        other => t!("link-why-other", code = other.to_owned()),
    }
}

/// The page the platform named (Twitch's, or the SyrnykCast site the streamer typed) gets a
/// button; any other kind of address is only shown.
fn approve<'a>(code: &str, url: &str, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut part = column![
        widgets::body(t!("link-code")),
        text(code.to_owned()).size(size::TITLE).font(Font {
            weight: font::Weight::Bold,
            ..Font::MONOSPACE
        }),
    ]
    .spacing(size::S);
    if url.starts_with("https://") || url.starts_with("http://") {
        part = part.push(widgets::primary(
            t!("link-open-approve"),
            Some(Message::OpenUrl(url.to_owned())),
            c,
        ));
    }
    if !url.is_empty() {
        part = part.push(widgets::muted(widgets::short(url, widgets::NAME_CHARS), c));
    }
    part.into()
}

fn card<'a>(kind: Kind, platform: &Platform, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut part = column![
        widgets::heading(kind.name.to_owned()),
        status(kind.name, &platform.link, app),
    ]
    .spacing(size::M);
    if platform.sign_in_again {
        part = part.push(widgets::status(
            t!("link-twitch-again"),
            widgets::Tone::Wait,
            c,
        ));
    }
    match &platform.link {
        Link::Off | Link::NeedsSetup { .. } => {
            let ready = !kind.typed.trim().is_empty() || kind.saved.is_some();
            part = part.push(widgets::muted(kind.hint, c)).push(widgets::field(
                kind.field_label,
                &kind.typed,
                move |s| msg((kind.on_input)(s)),
                ready.then_some(msg(kind.connect.clone())),
                false,
            ));
            if let Some(saved) = &kind.saved {
                // The value on its own line, cut: an address is one long word that will not wrap.
                part = part.push(
                    column![
                        widgets::muted(t!("link-saved"), c),
                        widgets::muted(widgets::short(saved, widgets::NAME_CHARS), c),
                    ]
                    .spacing(size::XS),
                );
            }
            part = part.push(widgets::primary(
                t!("link-connect"),
                ready.then_some(msg(kind.connect)),
                c,
            ));
        }
        Link::Pairing { code, approve_url } => {
            part = part
                .push(approve(code, approve_url, app))
                .push(widgets::secondary(
                    t!("link-cancel"),
                    Some(msg(kind.disconnect)),
                    c,
                ));
        }
        Link::Connecting | Link::Connected { .. } => {
            if platform.sign_in_again {
                let again = kind.saved.is_some().then_some(msg(kind.connect.clone()));
                part = part.push(widgets::primary(t!("link-sign-in-again"), again, c));
            }
            part = part.push(widgets::secondary(
                t!("link-disconnect"),
                Some(msg(kind.disconnect)),
                c,
            ));
        }
    }
    widgets::card(part, c)
}

/// Both cards.
pub fn view(app: &App) -> Element<'_, Message> {
    let Some(data) = &app.data else {
        return column![].into();
    };
    let r = &data.rewards;
    let twitch = Kind {
        name: "Twitch",
        hint: t!("link-twitch-hint"),
        field_label: t!("link-twitch-id"),
        typed: app.links.twitch_id.clone(),
        saved: r.twitch.client_id.clone().filter(|s| !s.is_empty()),
        on_input: LinksMsg::TwitchId,
        connect: LinksMsg::ConnectTwitch,
        disconnect: LinksMsg::DisconnectTwitch,
    };
    let syrnykcast = Kind {
        name: "SyrnykCast",
        hint: t!("link-syrnykcast-hint"),
        field_label: t!("link-syrnykcast-url"),
        typed: app.links.syrnykcast_url.clone(),
        saved: r.syrnykcast.url.clone().filter(|s| !s.is_empty()),
        on_input: LinksMsg::SyrnykcastUrl,
        connect: LinksMsg::ConnectSyrnykcast,
        disconnect: LinksMsg::DisconnectSyrnykcast,
    };
    column![
        card(twitch, &r.twitch, app),
        card(syrnykcast, &r.syrnykcast, app)
    ]
    .spacing(size::M)
    .into()
}
