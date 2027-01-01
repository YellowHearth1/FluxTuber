//! «Колаб з іншою кімнатою» on the Room page: linking this FluxTuber with another host's.

use iced::Task;

use super::{App, Message};
use crate::api::{ApiError, CollabView, P2pMode, P2pSettings, RoomLook};
use crate::i18n::t;

/// What the card keeps between clicks.
#[derive(Debug, Default)]
pub struct Form {
    /// The room name as it is being typed; `None` while it shows the saved one.
    pub name: Option<String>,
    /// The collab link just made, shown once.
    pub made: Option<String>,
    /// A link from another host, as typed.
    pub link: String,
    /// The room that link leads to, for the host to check before saying yes.
    pub look: Option<(String, RoomLook)>,
    /// How collabs by key connect, while being changed: the settings and the addresses as typed.
    pub p2p: Option<(P2pSettings, String)>,
}

#[derive(Debug, Clone)]
pub enum CollabMsg {
    Name(String),
    SaveName,
    /// `true`: a link by key, which needs no domain.
    MakeLink(bool),
    P2pMode(P2pMode),
    P2pRelay(String),
    /// Addresses friends try first, as typed: separated by commas or spaces.
    P2pHints(String),
    SaveP2p,
    /// Copy this room's direct-connection key, for the list of an own relay.
    CopyP2pId,
    Made(Result<String, ApiError>),
    CopyMade,
    Link(String),
    Look,
    Looked(Result<RoomLook, ApiError>),
    /// The host checked the other room and says yes.
    Join,
    CancelLook,
    Approve(String),
    /// Show one of this host's people in linked rooms, or stop.
    Share(String, bool),
    Break(String),
    /// Let effects from that room's viewers play here, or stop.
    Effects(String, bool),
    /// Show one of that room's people on this stream (`true`) or keep them off: the link's
    /// key and their full id.
    Show(String, String, bool),
    /// A linked room's person (link key, full id) wears one of this server's own avatars, or
    /// theirs again with `None`.
    OwnAvatar(String, String, Option<String>),
    Tick,
    Read(Result<CollabView, ApiError>),
    /// A change went through; read the card again.
    Done(Result<(), ApiError>),
}

fn msg(m: CollabMsg) -> Message {
    Message::Collab(m)
}

impl App {
    pub(crate) fn collab_view(&self) -> CollabView {
        self.data
            .as_ref()
            .map(|d| d.collab.clone())
            .unwrap_or_default()
    }

    /// While any other room is linked or asking, the card is read again every few seconds.
    pub(crate) fn collab_live(&self) -> bool {
        !self.collab_view().links.is_empty()
    }

    /// The collab-by-key settings being changed, starting from the saved ones.
    fn p2p_form(&mut self) -> &mut (P2pSettings, String) {
        let saved = self.collab_view().p2p.settings;
        self.collab.p2p.get_or_insert_with(|| {
            let hints = saved.hints.join(", ");
            (saved, hints)
        })
    }

    fn reread_collab(&self) -> Task<Message> {
        Task::perform(self.client.clone().collab(), |r| msg(CollabMsg::Read(r)))
    }

    pub(super) fn update_collab(&mut self, message: CollabMsg) -> Task<Message> {
        let client = self.client.clone();
        let done = |r| msg(CollabMsg::Done(r));
        match message {
            CollabMsg::Name(name) => {
                self.collab.name = Some(name);
                Task::none()
            }
            CollabMsg::SaveName => {
                let Some(name) = self.collab.name.take() else {
                    return Task::none();
                };
                let settings = self
                    .data
                    .as_ref()
                    .map(|d| d.room.settings)
                    .unwrap_or_default();
                Task::perform(client.set_room_name(settings, name), done)
            }
            CollabMsg::MakeLink(by_key) => {
                Task::perform(client.make_collab_link(by_key), |r| msg(CollabMsg::Made(r)))
            }
            CollabMsg::P2pMode(mode) => {
                self.p2p_form().0.mode = mode;
                Task::none()
            }
            CollabMsg::P2pRelay(relay) => {
                self.p2p_form().0.relay = relay;
                Task::none()
            }
            CollabMsg::P2pHints(hints) => {
                self.p2p_form().1 = hints;
                Task::none()
            }
            CollabMsg::CopyP2pId => match self.collab_view().p2p.status.id {
                Some(id) => {
                    self.notice = Some(t!("notice-copied"));
                    iced::clipboard::write(id)
                }
                None => Task::none(),
            },
            CollabMsg::SaveP2p => {
                let Some((mut settings, hints)) = self.collab.p2p.take() else {
                    return Task::none();
                };
                settings.hints = split_hints(&hints);
                Task::perform(client.set_p2p(settings), done)
            }
            CollabMsg::Made(Ok(link)) => {
                self.notice = Some(t!("notice-copied"));
                self.collab.made = Some(link.clone());
                Task::batch([iced::clipboard::write(link), self.reread_collab()])
            }
            CollabMsg::CopyMade => match self.collab.made.clone() {
                Some(link) => {
                    self.notice = Some(t!("notice-copied"));
                    iced::clipboard::write(link)
                }
                None => Task::none(),
            },
            CollabMsg::Link(link) => {
                self.collab.link = link;
                Task::none()
            }
            CollabMsg::Look => {
                self.error = None;
                let link = self.collab.link.trim().to_owned();
                Task::perform(client.look_collab(link), |r| msg(CollabMsg::Looked(r)))
            }
            CollabMsg::Looked(Ok(look)) => {
                self.collab.look = Some((self.collab.link.trim().to_owned(), look));
                Task::none()
            }
            CollabMsg::Join => match self.collab.look.take() {
                Some((link, look)) => {
                    self.collab.link.clear();
                    Task::perform(client.join_collab(link, look.key), done)
                }
                None => Task::none(),
            },
            CollabMsg::CancelLook => {
                self.collab.look = None;
                Task::none()
            }
            CollabMsg::Approve(key) => Task::perform(client.approve_collab(key), done),
            CollabMsg::Share(id, on) => {
                if let Some(data) = &mut self.data {
                    data.collab.shared.retain(|s| *s != id);
                    if on {
                        data.collab.shared.push(id.clone());
                    }
                }
                Task::perform(client.share_collab(id, on), done)
            }
            CollabMsg::Break(key) => Task::perform(client.break_collab(key), done),
            CollabMsg::Show(key, person, on) => {
                if let Some(data) = &mut self.data
                    && let Some(p) = data
                        .linked_people
                        .iter_mut()
                        .find(|p| p.link == key && p.person == person)
                {
                    p.visible = on;
                }
                Task::perform(client.collab_hide(key, person, !on), done)
            }
            CollabMsg::OwnAvatar(key, person, avatar) => {
                Task::perform(client.collab_own_avatar(key, person, avatar), done)
            }
            CollabMsg::Effects(key, on) => {
                if let Some(data) = &mut self.data
                    && let Some(link) = data.collab.links.iter_mut().find(|l| l.key == key)
                {
                    link.effects = on;
                }
                Task::perform(client.collab_effects(key, on), done)
            }
            CollabMsg::Tick | CollabMsg::Done(Ok(())) => self.reread_collab(),
            CollabMsg::Read(Ok(view)) => {
                if let Some(data) = &mut self.data {
                    data.collab = view;
                }
                Task::none()
            }
            // A missed reading shows the old state a moment longer.
            CollabMsg::Read(Err(_)) => Task::none(),
            CollabMsg::Made(Err(e)) | CollabMsg::Looked(Err(e)) | CollabMsg::Done(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
        }
    }
}

/// Addresses as typed, one per comma or space.
pub(crate) fn split_hints(text: &str) -> Vec<String> {
    text.split([',', ' ', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_split_on_commas_and_spaces() {
        assert_eq!(
            super::split_hints(" a.example:7880, 203.0.113.7:7880  [2001:db8::1]:7880,"),
            vec!["a.example:7880", "203.0.113.7:7880", "[2001:db8::1]:7880"]
        );
    }
}
