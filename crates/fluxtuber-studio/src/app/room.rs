//! The room page: what the host types and chooses before making an invite, and what the
//! buttons do.

use iced::Task;

use super::{App, Message};
use crate::api::{InviteChoice, PersonAction, RoomSettings};
use crate::i18n::t;

/// How long a new invite works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lasts {
    Day,
    #[default]
    Week,
    Month,
    Forever,
}

impl Lasts {
    pub const ALL: [Lasts; 4] = [Lasts::Day, Lasts::Week, Lasts::Month, Lasts::Forever];

    /// In hours, as the server takes it.
    fn hours(self) -> Option<u64> {
        match self {
            Lasts::Day => Some(24),
            Lasts::Week => Some(24 * 7),
            Lasts::Month => Some(24 * 30),
            Lasts::Forever => None,
        }
    }
}

/// What is typed and chosen on the room page.
#[derive(Debug)]
pub struct Form {
    /// The client secret being typed; cleared as soon as it is sent.
    pub secret: String,
    pub label: String,
    /// The new invite lets one person in.
    pub once: bool,
    pub lasts: Lasts,
    /// People who come with the new invite need no approval.
    pub auto_approve: bool,
    /// The last invite made, shown until another page opens: its link is not shown again.
    pub link: Option<String>,
    /// The same link as a QR code, for a friend's phone.
    pub qr: Option<iced::widget::image::Handle>,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            secret: String::new(),
            label: String::new(),
            once: true,
            lasts: Lasts::default(),
            auto_approve: false,
            link: None,
            qr: None,
        }
    }
}

/// Room page messages.
#[derive(Debug, Clone)]
pub enum RoomMsg {
    Secret(String),
    SaveSecret,
    ForgetSecret,
    Label(String),
    Once(bool),
    Lasts(Lasts),
    AutoApprove(bool),
    MakeInvite,
    /// The server made the invite: its link, or why not.
    InviteMade(Result<String, crate::api::ApiError>),
    CopyLink,
    Revoke(String),
    /// Take a member's FluxTuber program back.
    RevokeDevice(String),
    Person(String, PersonAction),
    ReviewAvatars(bool),
    MaxMembers(usize),
    GuestMics(bool),
    Door(crate::api::DoorMode),
}

impl App {
    pub(super) fn update_room(&mut self, message: RoomMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            RoomMsg::Secret(value) => {
                self.room.secret = value;
                Task::none()
            }
            RoomMsg::SaveSecret => {
                let secret = std::mem::take(&mut self.room.secret);
                self.act(client.set_oauth_secret(secret))
            }
            RoomMsg::ForgetSecret => self.act(client.forget_oauth_secret()),
            RoomMsg::Label(value) => {
                self.room.label = value;
                Task::none()
            }
            RoomMsg::Once(on) => {
                self.room.once = on;
                Task::none()
            }
            RoomMsg::Lasts(lasts) => {
                self.room.lasts = lasts;
                Task::none()
            }
            RoomMsg::AutoApprove(on) => {
                self.room.auto_approve = on;
                Task::none()
            }
            RoomMsg::MakeInvite => {
                let choice = InviteChoice {
                    label: self.room.label.trim().to_owned(),
                    once: self.room.once,
                    hours: self.room.lasts.hours(),
                    auto_approve: self.room.auto_approve,
                };
                self.error = None;
                self.notice = None;
                Task::perform(client.add_invite(choice), |r| {
                    Message::Room(RoomMsg::InviteMade(r))
                })
            }
            RoomMsg::InviteMade(Ok(link)) => {
                self.room.label.clear();
                self.notice = Some(t!("notice-copied"));
                self.room.qr = crate::qr::picture(&link);
                self.room.link = Some(link.clone());
                Task::batch([iced::clipboard::write(link), self.refresh()])
            }
            RoomMsg::InviteMade(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
            RoomMsg::CopyLink => match self.room.link.clone() {
                Some(link) => {
                    self.notice = Some(t!("notice-copied"));
                    iced::clipboard::write(link)
                }
                None => Task::none(),
            },
            RoomMsg::Revoke(id) => self.act(client.revoke_invite(id)),
            RoomMsg::RevokeDevice(id) => self.act(client.revoke_device(id)),
            RoomMsg::Person(person, action) => self.act(client.room_person(person, action)),
            RoomMsg::ReviewAvatars(on) => self.set_room(|s| s.review_avatars = on),
            RoomMsg::MaxMembers(n) => self.set_room(|s| s.max_members = n),
            RoomMsg::GuestMics(on) => self.set_room(|s| s.guest_mics = on),
            RoomMsg::Door(mode) => self.set_room(|s| s.door = mode),
        }
    }

    fn set_room(&mut self, change: impl FnOnce(&mut RoomSettings)) -> Task<Message> {
        let mut settings = self
            .data
            .as_ref()
            .map(|d| d.room.settings)
            .unwrap_or_default();
        change(&mut settings);
        let client = self.client.clone();
        self.act(client.set_room_settings(settings))
    }
}
