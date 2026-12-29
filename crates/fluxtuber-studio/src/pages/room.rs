//! Room page: friends come in through invite links and sign in with Fluxer; the streamer
//! makes the links, lets people in and keeps people out.

use iced::widget::{Column, checkbox, column, row, text_input};
use iced::{Alignment, Element, Length};

use crate::api::{DeviceView, DoorMode, Guest, InviteView, PersonAction, Review, RoomView};
use crate::app::{App, Lasts, Message, RoomMsg};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

/// The member limits to choose from.
const MAX_MEMBERS: [usize; 5] = [5, 10, 25, 50, 100];

fn lasts_name(lasts: Lasts) -> String {
    match lasts {
        Lasts::Day => t!("room-lasts-day"),
        Lasts::Week => t!("room-lasts-week"),
        Lasts::Month => t!("room-lasts-month"),
        Lasts::Forever => t!("room-lasts-forever"),
    }
}

fn members_name(n: usize) -> String {
    t!("room-max-members-n", n = n)
}

fn person_button<'a>(
    label: String,
    person: &str,
    action: PersonAction,
    c: Colors,
) -> Element<'a, Message> {
    let message = Some(Message::Room(RoomMsg::Person(person.to_owned(), action)));
    match action {
        PersonAction::Ban => widgets::danger(label, message, c),
        PersonAction::Approve | PersonAction::ShowAvatar => widgets::primary(label, message, c),
        _ => widgets::secondary(label, message, c),
    }
}

/// One person with their buttons.
/// What the guest's avatar is doing, in a line.
fn avatar_line(guest: &Guest) -> Option<String> {
    let a = guest.avatar.as_ref()?;
    let name = widgets::short(&a.name, widgets::NAME_CHARS);
    Some(match a.review {
        Review::Pending => t!("room-avatar-pending", name = name),
        Review::Shown => t!("room-avatar-shown", name = name),
        Review::Refused => t!("room-avatar-refused", name = name),
    })
}

/// The look and the two decisions for an avatar that waits.
fn avatar_buttons<'a>(app: &App, guest: &Guest, c: Colors) -> Vec<Element<'a, Message>> {
    if guest.avatar.as_ref().map(|a| a.review) != Some(Review::Pending) {
        return Vec::new();
    }
    vec![
        widgets::secondary(
            t!("room-avatar-look"),
            Some(Message::OpenUrl(app.client.review_url(&guest.person))),
            c,
        ),
        person_button(
            t!("room-avatar-show"),
            &guest.person,
            PersonAction::ShowAvatar,
            c,
        ),
        person_button(
            t!("room-avatar-refuse"),
            &guest.person,
            PersonAction::RefuseAvatar,
            c,
        ),
    ]
}

fn guest_row<'a>(
    guest: &Guest,
    mics: usize,
    buttons: Vec<Element<'a, Message>>,
    c: Colors,
) -> Element<'a, Message> {
    let mic = (mics > 0).then(|| widgets::status(t!("room-mic-on", n = mics), Tone::Good, c));
    row![
        column![
            widgets::body(widgets::short(guest.name(), widgets::NAME_CHARS)),
            widgets::muted(format!("@{}", guest.username), c),
        ]
        .push(avatar_line(guest).map(|line| widgets::muted(line, c)))
        .push(mic)
        .width(Length::Fill),
        widgets::actions(buttons),
    ]
    .spacing(size::M)
    .align_y(Alignment::Center)
    .into()
}

/// A member's own FluxTuber program, under the member.
fn device_row<'a>(device: &DeviceView, c: Colors) -> Element<'a, Message> {
    row![
        iced::widget::container(widgets::muted(
            t!(
                "room-device",
                name = widgets::short(&device.name, widgets::NAME_CHARS)
            ),
            c
        ))
        .width(Length::Fill),
        widgets::secondary(
            t!("room-device-revoke"),
            Some(Message::Room(RoomMsg::RevokeDevice(device.id.clone()))),
            c
        ),
    ]
    .spacing(size::M)
    .padding([0.0, size::L])
    .align_y(Alignment::Center)
    .into()
}

/// Signing in with Fluxer: the client secret, and the address to register on the application.
fn sign_in<'a>(app: &'a App, room: &'a RoomView, c: Colors) -> Element<'a, Message> {
    let door = &room.door;
    let mut body = column![].spacing(size::S);
    if door.ready {
        body = body.push(widgets::status(t!("room-signin-ready"), Tone::Good, c));
    } else if !app.data.as_ref().is_some_and(|d| d.fluxer.has_token) {
        body = body.push(widgets::status(t!("room-signin-needs-bot"), Tone::Wait, c));
    }
    if let Some(uri) = &door.redirect_uri {
        body = body.push(widgets::muted(t!("room-redirect-hint"), c)).push(
            row![
                text_input("", uri).padding(size::S).size(size::TEXT_S),
                widgets::secondary(t!("room-copy"), Some(Message::CopyText(uri.clone())), c),
            ]
            .spacing(size::S)
            .align_y(Alignment::Center),
        );
    }
    if door.has_secret {
        body = body.push(widgets::secondary(
            t!("room-secret-forget"),
            Some(Message::Room(RoomMsg::ForgetSecret)),
            c,
        ));
    } else {
        let save =
            (!app.room.secret.trim().is_empty()).then_some(Message::Room(RoomMsg::SaveSecret));
        body = body
            .push(widgets::field(
                t!("room-secret"),
                &app.room.secret,
                |v| Message::Room(RoomMsg::Secret(v)),
                save.clone(),
                true,
            ))
            .push(widgets::muted(t!("room-secret-hint"), c))
            .push(widgets::primary(t!("room-secret-save"), save, c));
    }
    widgets::step(1, door.ready, t!("room-step-signin"), body.into(), c)
}

/// Making a new invite link.
fn new_invite<'a>(app: &'a App, c: Colors) -> Element<'a, Message> {
    let form = &app.room;
    let mut body = column![
        widgets::field(
            t!("room-invite-label"),
            &form.label,
            |v| Message::Room(RoomMsg::Label(v)),
            None,
            false
        ),
        checkbox(form.once)
            .label(t!("room-invite-once"))
            .on_toggle(|on| Message::Room(RoomMsg::Once(on))),
        widgets::choose(
            t!("room-invite-lasts"),
            widgets::picks(&Lasts::ALL, lasts_name),
            form.lasts,
            |l| Message::Room(RoomMsg::Lasts(l)),
        ),
        checkbox(form.auto_approve)
            .label(t!("room-invite-auto"))
            .on_toggle(|on| Message::Room(RoomMsg::AutoApprove(on))),
        widgets::primary(
            t!("room-invite-make"),
            Some(Message::Room(RoomMsg::MakeInvite)),
            c
        ),
    ]
    .spacing(size::S);
    if let Some(link) = &form.link {
        body = body
            .push(widgets::status(t!("room-invite-made"), Tone::Good, c))
            .push(
                row![
                    text_input("", link).padding(size::S).size(size::TEXT_S),
                    widgets::secondary(t!("room-copy"), Some(Message::Room(RoomMsg::CopyLink)), c),
                ]
                .spacing(size::S)
                .align_y(Alignment::Center),
            );
        if let Some(qr) = &form.qr {
            body = body
                .push(widgets::muted(t!("room-invite-qr"), c))
                .push(iced::widget::image(qr.clone()).width(Length::Fixed(220.0)));
        }
    }
    widgets::step(
        2,
        form.link.is_some(),
        t!("room-step-invite"),
        body.into(),
        c,
    )
}

/// The server's invite behind `/join` in an open or moderated room.
const DOOR_INVITE: &str = "door";

fn invite_line(invite: &InviteView) -> String {
    let label = if invite.id == DOOR_INVITE {
        t!("room-invite-door")
    } else if invite.label.is_empty() {
        t!("room-invite-unnamed")
    } else {
        widgets::short(&invite.label, widgets::NAME_CHARS)
    };
    let state = if invite.open {
        t!("room-invite-open", used = invite.used)
    } else {
        t!("room-invite-closed", used = invite.used)
    };
    format!("{label} · {state}")
}

fn invites<'a>(room: &'a RoomView, c: Colors) -> Option<Element<'a, Message>> {
    if room.invites.is_empty() {
        return None;
    }
    let mut list = Column::new()
        .spacing(size::S)
        .push(widgets::heading(t!("room-invites")));
    for invite in &room.invites {
        let revoke = invite
            .open
            .then(|| Message::Room(RoomMsg::Revoke(invite.id.clone())));
        list = list.push(
            row![
                iced::widget::container(widgets::body(invite_line(invite))).width(Length::Fill),
                widgets::secondary(t!("room-invite-revoke"), revoke, c),
            ]
            .spacing(size::M)
            .align_y(Alignment::Center),
        );
        if invite.id == DOOR_INVITE
            && invite.open
            && let Some(page) = &room.door.join_page
        {
            list = list.push(
                row![
                    text_input("", page).padding(size::S).size(size::TEXT_S),
                    widgets::secondary(t!("room-copy"), Some(Message::CopyText(page.clone())), c),
                ]
                .spacing(size::S)
                .align_y(Alignment::Center),
            );
        }
    }
    Some(widgets::card(list, c))
}

fn people<'a>(app: &App, room: &'a RoomView, c: Colors) -> Vec<Element<'a, Message>> {
    let mut cards = Vec::new();
    if !room.requests.is_empty() {
        let mut list = Column::new()
            .spacing(size::S)
            .push(widgets::heading(t!("room-waiting")));
        for g in &room.requests {
            list = list.push(guest_row(
                g,
                0,
                vec![
                    person_button(t!("room-approve"), &g.person, PersonAction::Approve, c),
                    person_button(t!("room-deny"), &g.person, PersonAction::Deny, c),
                    person_button(t!("room-ban"), &g.person, PersonAction::Ban, c),
                ],
                c,
            ));
        }
        cards.push(widgets::card(list, c));
    }
    let mut list = Column::new().spacing(size::S).push(widgets::heading(t!(
        "room-members",
        n = room.members.len(),
        max = room.settings.max_members
    )));
    if room.members.is_empty() {
        list = list.push(widgets::muted(t!("room-members-none"), c));
    }
    for g in &room.members {
        let mut buttons = avatar_buttons(app, g, c);
        buttons.push(person_button(
            t!("room-kick"),
            &g.person,
            PersonAction::Kick,
            c,
        ));
        buttons.push(person_button(
            t!("room-ban"),
            &g.person,
            PersonAction::Ban,
            c,
        ));
        let mics = room.mics.get(&g.person).copied().unwrap_or(0);
        list = list.push(guest_row(g, mics, buttons, c));
        for d in room.devices.iter().filter(|d| d.person == g.person) {
            list = list.push(device_row(d, c));
        }
    }
    cards.push(widgets::card(list, c));
    if !room.bans.is_empty() {
        let mut list = Column::new()
            .spacing(size::S)
            .push(widgets::heading(t!("room-bans")));
        for b in &room.bans {
            let name = if b.name.is_empty() {
                b.person.clone()
            } else {
                b.name.clone()
            };
            list = list.push(
                row![
                    iced::widget::container(widgets::body(widgets::short(
                        &name,
                        widgets::NAME_CHARS
                    )))
                    .width(Length::Fill),
                    person_button(t!("room-unban"), &b.person, PersonAction::Unban, c),
                ]
                .spacing(size::M)
                .align_y(Alignment::Center),
            );
        }
        cards.push(widgets::card(list, c));
    }
    cards
}

fn door_name(mode: DoorMode) -> String {
    match mode {
        DoorMode::Off => t!("room-door-off"),
        DoorMode::Moderated => t!("room-door-moderated"),
        DoorMode::Open => t!("room-door-open"),
    }
}

/// The page for everyone: off, with the host's approval, or straight in.
fn door<'a>(room: &'a RoomView, c: Colors) -> Element<'a, Message> {
    let s = room.settings;
    let mut part = column![].spacing(size::S);
    if room.door.door_from_command_line {
        part = part
            .push(widgets::muted(t!("room-door"), c))
            .push(widgets::body(door_name(s.door)))
            .push(widgets::muted(t!("room-door-command-line"), c));
    } else {
        part = part
            .push(widgets::choose(
                t!("room-door"),
                widgets::picks(&DoorMode::ALL, door_name),
                s.door,
                |m| Message::Room(RoomMsg::Door(m)),
            ))
            .push(widgets::muted(t!("room-door-hint"), c));
    }
    part.into()
}

fn settings<'a>(room: &'a RoomView, c: Colors) -> Element<'a, Message> {
    let s = room.settings;
    widgets::card(
        column![
            widgets::heading(t!("room-settings")),
            checkbox(s.review_avatars)
                .label(t!("room-review-avatars"))
                .on_toggle(|on| Message::Room(RoomMsg::ReviewAvatars(on))),
            checkbox(s.guest_mics)
                .label(t!("room-guest-mics"))
                .on_toggle(|on| Message::Room(RoomMsg::GuestMics(on))),
            widgets::choose(
                t!("room-max-members"),
                widgets::picks(&MAX_MEMBERS, members_name),
                s.max_members,
                |n| Message::Room(RoomMsg::MaxMembers(n)),
            ),
            door(room, c),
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
    let room = &data.room;
    let mut page = column![
        widgets::title(t!("room-title")),
        widgets::muted(t!("room-intro"), c)
    ]
    .spacing(size::M);
    if !room.door.open {
        return page
            .push(super::join::card(app, c))
            .push(super::collab::card(app, c))
            .push(widgets::card(
                column![
                    widgets::status(t!("room-closed"), Tone::Quiet, c),
                    widgets::body(t!("room-closed-hint")),
                    widgets::secondary(
                        t!("room-closed-guide"),
                        Some(Message::OpenUrl(t!("room-guide-url"))),
                        c
                    ),
                ]
                .spacing(size::S),
                c,
            ))
            .into();
    }
    page = page.push(sign_in(app, room, c)).push(new_invite(app, c));
    page = page.extend(people(app, room, c));
    page = page.push(invites(room, c));
    page.push(settings(room, c))
        .push(super::collab::card(app, c))
        .push(super::join::card(app, c))
        .into()
}
