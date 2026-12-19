//! Fluxer page: make the bot, give it the token, invite it, and say "this is me".

use iced::widget::{column, container, row};
use iced::{Element, Length};

use crate::api::{Fluxer, Link, Person};
use crate::app::{App, FluxerMsg, Message};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::size;
use crate::widgets::{self, Tone};

fn msg(m: FluxerMsg) -> Message {
    Message::Fluxer(m)
}

fn person_name(p: &Person) -> String {
    widgets::short(
        p.name.as_deref().unwrap_or(&p.fluxer_user_id),
        widgets::NAME_CHARS,
    )
}

/// How the bot stands, in one coloured line.
fn bot_status<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if let Some(reason) = &f.bot.refused {
        return widgets::status(t!("bot-refused", reason = reason.clone()), Tone::Bad, c);
    }
    match &f.bot.link {
        Link::Off => widgets::status(t!("bot-off"), Tone::Quiet, c),
        Link::Connecting | Link::Pairing { .. } => {
            widgets::status(t!("bot-connecting"), Tone::Wait, c)
        }
        Link::Connected { name } => {
            let name = name.clone().unwrap_or_default();
            let line = match (&f.bot.target_channel_name, f.bot.joined) {
                (Some(channel), true) => t!("bot-in-voice", name = name, channel = channel.clone()),
                _ => t!("bot-online", name = name),
            };
            widgets::status(line, Tone::Good, c)
        }
        Link::NeedsSetup { reason } => widgets::status(
            t!(
                "bot-needs-setup",
                reason = super::error_text(&crate::api::ApiError {
                    code: reason.clone(),
                    detail: reason.clone(),
                })
            ),
            Tone::Bad,
            c,
        ),
    }
}

fn token_part<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if f.has_token {
        return column![
            widgets::status(t!("token-saved"), Tone::Good, c),
            widgets::danger(t!("token-forget"), Some(msg(FluxerMsg::ForgetToken)), c),
        ]
        .spacing(size::S)
        .into();
    }
    let ready = !app.fluxer.token.trim().is_empty();
    column![
        widgets::field(
            t!("token-label"),
            &app.fluxer.token,
            |v| msg(FluxerMsg::Token(v)),
            ready.then_some(msg(FluxerMsg::SaveToken)),
            true,
        ),
        widgets::muted(t!("token-private"), c),
        widgets::primary(t!("save"), ready.then_some(msg(FluxerMsg::SaveToken)), c),
    ]
    .spacing(size::S)
    .into()
}

fn invite_part<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    match &f.invite_url {
        Some(url) => column![
            widgets::muted(t!("invite-hint"), c),
            widgets::primary(t!("invite-open"), Some(Message::OpenUrl(url.clone())), c),
        ]
        .spacing(size::S)
        .into(),
        None => widgets::muted(t!("invite-later"), c),
    }
}

fn me_part<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut part = column![].spacing(size::S);
    if let Some(id) = &f.follow {
        let who = f
            .bot
            .people
            .iter()
            .find(|p| &p.fluxer_user_id == id)
            .map_or_else(|| id.clone(), person_name);
        part = part.push(widgets::status(t!("follow-who", name = who), Tone::Good, c));
        part = part.push(widgets::secondary(
            t!("follow-stop"),
            Some(msg(FluxerMsg::StopFollow)),
            c,
        ));
        return part.into();
    }
    if f.bot.people.is_empty() {
        return widgets::muted(t!("me-nobody"), c);
    }
    for p in &f.bot.people {
        let place = widgets::short(
            p.channel_name.as_deref().unwrap_or_default(),
            widgets::NAME_CHARS,
        );
        part = part.push(
            row![
                column![widgets::body(person_name(p)), widgets::muted(place, c)]
                    .width(Length::Fill),
                widgets::primary(
                    t!("me-this-is-me"),
                    Some(msg(FluxerMsg::ItsMe(p.clone()))),
                    c
                ),
            ]
            .spacing(size::M),
        );
    }
    part.into()
}

fn friends_part<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let on_stream = |id: &str| {
        app.data
            .as_ref()
            .is_some_and(|d| d.participants.iter().any(|p| p.fluxer_user_id == id))
    };
    let others: Vec<&Person> = f
        .bot
        .people
        .iter()
        .filter(|p| f.follow.as_deref() != Some(p.fluxer_user_id.as_str()))
        .collect();
    if others.is_empty() {
        return widgets::muted(t!("friends-nobody"), c);
    }
    let mut part = column![].spacing(size::S);
    for p in others {
        let added = on_stream(&p.fluxer_user_id);
        let button = if added {
            widgets::secondary(t!("friends-added"), None, c)
        } else {
            widgets::secondary(
                t!("friends-add"),
                Some(msg(FluxerMsg::AddFriend(p.clone()))),
                c,
            )
        };
        part = part.push(
            row![
                container(widgets::body(person_name(p))).width(Length::Fill),
                button
            ]
            .spacing(size::M)
            .align_y(iced::Alignment::Center),
        );
    }
    part.into()
}

fn manual_part<'a>(app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    widgets::card(
        column![
            widgets::heading(t!("manual-title")),
            widgets::field(
                t!("follow-id-label"),
                &app.fluxer.follow,
                |v| msg(FluxerMsg::Follow(v)),
                Some(msg(FluxerMsg::SaveFollow)),
                false,
            ),
            widgets::secondary(t!("save"), Some(msg(FluxerMsg::SaveFollow)), c),
            widgets::field(
                t!("instance-label"),
                &app.fluxer.instance,
                |v| msg(FluxerMsg::Instance(v)),
                None,
                false,
            ),
            widgets::field(
                t!("gateway-label"),
                &app.fluxer.gateway,
                |v| msg(FluxerMsg::Gateway(v)),
                None,
                false,
            ),
            widgets::muted(t!("address-hint"), c),
            widgets::secondary(t!("save"), Some(msg(FluxerMsg::SaveAddress)), c),
        ]
        .spacing(size::S),
        c,
    )
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    let f = &data.fluxer;
    let connected = matches!(f.bot.link, Link::Connected { .. });
    let mut page = column![
        widgets::title(t!("voice-title")),
        widgets::muted(t!("voice-intro"), c),
        bot_status(f, app),
    ]
    .spacing(size::M);
    let steps: [(String, bool, Element<'_, Message>); 5] = [
        (
            t!("voice-step-make"),
            f.has_token,
            widgets::muted(t!("voice-step-make-hint"), c),
        ),
        (t!("voice-step-token"), f.has_token, token_part(f, app)),
        (
            t!("voice-step-invite"),
            connected && (f.bot.joined || !f.bot.people.is_empty()),
            invite_part(f, app),
        ),
        (t!("voice-step-me"), f.follow.is_some(), me_part(f, app)),
        (t!("voice-step-friends"), false, friends_part(f, app)),
    ];
    for (n, (label, done, content)) in steps.into_iter().enumerate() {
        page = page.push(widgets::step(n + 1, done, label, content, c));
    }
    if app.prefs.mode == Mode::Manual {
        page = page.push(manual_part(app));
    }
    page.into()
}
