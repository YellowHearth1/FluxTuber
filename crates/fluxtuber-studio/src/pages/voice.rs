//! Fluxer page: make the bot, give it the token, invite it, and say "this is me".

use iced::widget::{column, container, row, text_input};
use iced::{Element, Length};

use crate::api::{Fluxer, Link, Person};
use crate::app::{App, FluxerMsg, Message};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::size;
use crate::widgets::Pick;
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

/// What Fluxer's refusal code means for the streamer. Codes the gateway gives a bot that have a
/// plain answer get their own words; any other code is shown as it came.
fn refusal_text(code: &str) -> String {
    match code {
        // A peer-to-peer call has no voice server for the bot to sit on.
        "VOICE_P2P_CONSENT_REQUIRED" | "VOICE_P2P_UNAVAILABLE" | "PEER_TO_PEER" => {
            t!("bot-refused-p2p")
        }
        "VOICE_CHANNEL_FULL" => t!("bot-refused-full"),
        other => t!("bot-refused", reason = other.to_owned()),
    }
}

/// How the bot stands, in one coloured line.
fn bot_status<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    if let Some(code) = &f.bot.refused {
        return widgets::status(refusal_text(code), Tone::Bad, c);
    }
    match &f.bot.link {
        Link::Off => widgets::status(t!("bot-off"), Tone::Quiet, c),
        // Fluxer down or the network gone: a quiet word, as the stream itself goes on.
        Link::Connecting if f.bot.unreachable => {
            widgets::status(t!("bot-unreachable"), Tone::Wait, c)
        }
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
    let others: Vec<&Person> = f
        .bot
        .people
        .iter()
        .filter(|p| f.follow.as_deref() != Some(p.fluxer_user_id.as_str()))
        .collect();
    let mut part = column![].spacing(size::S);
    if others.is_empty() {
        part = part.push(widgets::muted(t!("friends-nobody"), c));
    }
    for p in others {
        part = part.push(friend_row(p, app));
    }
    if !f.bot.communities.is_empty() {
        part = part.push(community_part(f, app));
    }
    part.into()
}

/// The streamer's roster already holds this person.
fn on_stream(app: &App, id: &str) -> bool {
    app.data
        .as_ref()
        .is_some_and(|d| d.participants.iter().any(|p| p.fluxer_user_id == id))
}

/// A person with «Показати на стрімі», or «Уже на стрімі».
fn friend_row<'a>(p: &Person, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let button = if on_stream(app, &p.fluxer_user_id) {
        widgets::secondary(t!("friends-added"), None, c)
    } else {
        widgets::secondary(
            t!("friends-add"),
            Some(msg(FluxerMsg::AddFriend(p.clone()))),
            c,
        )
    };
    row![
        container(widgets::body(person_name(p))).width(Length::Fill),
        button
    ]
    .spacing(size::M)
    .align_y(iced::Alignment::Center)
    .into()
}

/// People shown from a community's list at once; the search finds the rest.
const MEMBERS_SHOWN: usize = 25;

/// Whether `p` fits what was typed: part of the name, any case, or the start of the ID.
pub(crate) fn fits(p: &Person, search: &str) -> bool {
    let search = search.trim();
    if search.is_empty() {
        return true;
    }
    p.fluxer_user_id.starts_with(search)
        || p.name
            .as_deref()
            .is_some_and(|n| n.to_lowercase().contains(&search.to_lowercase()))
}

/// A friend from the member list of a community the bot is in, when they are not in voice.
fn community_part<'a>(f: &Fluxer, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let form = &app.fluxer;
    let options: Vec<Pick<String>> = f
        .bot
        .communities
        .iter()
        .map(|g| Pick {
            value: g.id.clone(),
            label: widgets::short(&g.name, widgets::NAME_CHARS),
        })
        .collect();
    // With one community there is nothing to pick.
    let only = (f.bot.communities.len() == 1).then(|| f.bot.communities[0].id.clone());
    let picked = form.community.clone().or(only);
    let chosen = picked.clone().unwrap_or_default();
    let mut part = column![
        widgets::heading(t!("friends-community")),
        widgets::muted(t!("friends-community-hint"), c),
        widgets::choose(t!("friends-community-pick"), options, chosen, |id| {
            msg(FluxerMsg::Community(id))
        }),
    ]
    .spacing(size::S);
    if picked.is_none() {
        return part.into();
    }
    if form.reading_members {
        return part
            .push(widgets::status(
                t!("friends-community-reading"),
                Tone::Wait,
                c,
            ))
            .into();
    }
    if let Some(error) = &form.members_error {
        part = part.push(widgets::status(super::error_text(error), Tone::Bad, c));
    }
    let Some(members) = &form.members else {
        return part
            .push(widgets::secondary(
                t!("friends-community-read"),
                Some(msg(FluxerMsg::ReadMembers)),
                c,
            ))
            .into();
    };
    part = part.push(
        text_input(&t!("friends-community-search"), &form.member_search)
            .on_input(|v| msg(FluxerMsg::MemberSearch(v)))
            .padding(size::S),
    );
    let found: Vec<&Person> = members
        .people
        .iter()
        .filter(|p| fits(p, &form.member_search))
        .collect();
    if found.is_empty() {
        part = part.push(widgets::muted(t!("friends-community-none"), c));
    }
    for p in found.iter().take(MEMBERS_SHOWN) {
        part = part.push(friend_row(p, app));
    }
    if found.len() > MEMBERS_SHOWN {
        let more = (found.len() - MEMBERS_SHOWN).to_string();
        part = part.push(widgets::muted(t!("friends-community-more", n = more), c));
    }
    if members.cut {
        let n = members.people.len().to_string();
        part = part.push(widgets::muted(t!("friends-community-cut", n = n), c));
    }
    part.push(widgets::secondary(
        t!("friends-community-again"),
        Some(msg(FluxerMsg::ReadMembers)),
        c,
    ))
    .into()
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

#[cfg(test)]
mod tests {
    use super::{fits, refusal_text};
    use crate::api::Person;

    fn person(id: &str, name: Option<&str>) -> Person {
        Person {
            fluxer_user_id: id.into(),
            name: name.map(Into::into),
            channel_name: None,
            guild_name: None,
        }
    }

    #[test]
    fn the_search_finds_names_and_ids() {
        let p = person("1234567", Some("Олеся Квітка"));
        assert!(fits(&p, ""));
        assert!(fits(&p, "  "));
        assert!(fits(&p, "квіт"));
        assert!(fits(&p, "ОЛЕСЯ"));
        assert!(fits(&p, "1234"));
        assert!(!fits(&p, "4567"));
        assert!(!fits(&p, "Марко"));
        assert!(fits(&person("99", None), "9"));
        assert!(!fits(&person("99", None), "Марко"));
    }

    /// A peer-to-peer call and a full channel get their own advice; an unknown code is shown
    /// as it came so it can still be looked up.
    #[test]
    fn refusals_with_a_plain_answer_get_their_own_words() {
        let unknown = refusal_text("VOICE_SOMETHING_NEW");
        assert!(unknown.contains("VOICE_SOMETHING_NEW"));
        for code in [
            "VOICE_P2P_CONSENT_REQUIRED",
            "PEER_TO_PEER",
            "VOICE_CHANNEL_FULL",
        ] {
            let text = refusal_text(code);
            assert!(
                !text.contains(code),
                "{code} should be explained, not shown"
            );
            assert_ne!(text, unknown);
        }
        assert_eq!(
            refusal_text("VOICE_P2P_UNAVAILABLE"),
            refusal_text("VOICE_P2P_CONSENT_REQUIRED")
        );
    }
}
