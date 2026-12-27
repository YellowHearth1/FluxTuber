//! Fluxer page: the bot token, where the bot connects, and whom it follows.

use iced::Task;

use super::{App, Message};
use crate::api::{self, ApiError, Members, Participant, Person};

/// Fields typed on the Fluxer page.
#[derive(Debug, Default)]
pub struct Form {
    /// The token being typed. Cleared as soon as it is sent.
    pub token: String,
    /// Fluxer ID typed in "Вручну".
    pub follow: String,
    /// Instance address typed in "Вручну".
    pub instance: String,
    /// Gateway address typed in "Вручну".
    pub gateway: String,
    /// The community whose people are listed, or about to be.
    pub community: Option<String>,
    /// That community's people, once read.
    pub members: Option<Members>,
    /// The list is being read.
    pub reading_members: bool,
    /// Why the list could not be read.
    pub members_error: Option<ApiError>,
    /// Search over the list.
    pub member_search: String,
    synced: bool,
}

impl Form {
    /// Fills the manual fields from the server once, so typing is never overwritten.
    pub fn sync(&mut self, view: &api::Fluxer) {
        if self.synced {
            return;
        }
        self.synced = true;
        self.follow = view.follow.clone().unwrap_or_default();
        self.instance = view.instance.clone().unwrap_or_default();
        self.gateway = view.gateway_url.clone().unwrap_or_default();
    }
}

/// Fluxer page messages.
#[derive(Debug, Clone)]
pub enum FluxerMsg {
    /// Token field changed.
    Token(String),
    /// Save the token.
    SaveToken,
    /// Forget the token and stop the bot.
    ForgetToken,
    /// "Це я": follow this person and put them on the roster.
    ItsMe(Person),
    /// Put a friend from voice on the roster.
    AddFriend(Person),
    /// Fluxer ID field changed.
    Follow(String),
    /// Save the typed Fluxer ID.
    SaveFollow,
    /// Stop following anyone; the bot leaves voice.
    StopFollow,
    /// Instance field changed.
    Instance(String),
    /// Gateway field changed.
    Gateway(String),
    /// Save the addresses.
    SaveAddress,
    /// A community was picked for its member list.
    Community(String),
    /// Read the picked community's people.
    ReadMembers,
    /// The member list came, or not.
    Members(String, Result<Members, ApiError>),
    /// The search over the member list changed.
    MemberSearch(String),
}

/// The avatar a new person gets until the streamer picks one.
pub(crate) fn first_avatar(app: &App) -> String {
    app.data
        .as_ref()
        .and_then(|d| {
            d.avatars
                .iter()
                .find(|a| !a.builtin)
                .or_else(|| d.avatars.first())
        })
        .map(|a| a.id.clone())
        .unwrap_or_else(|| "example-rig".to_owned())
}

/// A roster entry for someone the bot sees in voice; an existing entry keeps its avatar.
fn roster_entry(app: &App, person: &Person) -> Participant {
    let existing = app.data.as_ref().and_then(|d| {
        d.participants
            .iter()
            .find(|p| p.fluxer_user_id == person.fluxer_user_id)
    });
    Participant {
        fluxer_user_id: person.fluxer_user_id.clone(),
        display_name: existing
            .map(|p| p.display_name.clone())
            .or_else(|| person.name.clone())
            .unwrap_or_else(|| person.fluxer_user_id.clone()),
        avatar: existing
            .map(|p| p.avatar.clone())
            .unwrap_or_else(|| first_avatar(app)),
        visible: existing.is_none_or(|p| p.visible),
        wardrobe: existing.map(|p| p.wardrobe.clone()).unwrap_or_default(),
        voice: existing.map(|p| p.voice).unwrap_or_default(),
        voice_delay_ms: existing.map_or(0, |p| p.voice_delay_ms),
    }
}

impl App {
    pub(super) fn update_fluxer(&mut self, message: FluxerMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            FluxerMsg::Token(value) => {
                self.fluxer.token = value;
                Task::none()
            }
            FluxerMsg::SaveToken => {
                let token = std::mem::take(&mut self.fluxer.token);
                self.act(client.set_token(token))
            }
            FluxerMsg::ForgetToken => self.act(client.forget_token()),
            FluxerMsg::ItsMe(person) => {
                self.fluxer.follow = person.fluxer_user_id.clone();
                let entry = roster_entry(self, &person);
                let follow = client.clone().set_follow(Some(person.fluxer_user_id));
                self.act(async move {
                    follow.await?;
                    client.put_participant(entry).await
                })
            }
            FluxerMsg::AddFriend(person) => {
                let entry = roster_entry(self, &person);
                self.act(client.put_participant(entry))
            }
            FluxerMsg::Follow(value) => {
                self.fluxer.follow = value
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(20)
                    .collect();
                Task::none()
            }
            FluxerMsg::SaveFollow => {
                let id = Some(self.fluxer.follow.clone()).filter(|s| !s.is_empty());
                self.act(client.set_follow(id))
            }
            FluxerMsg::StopFollow => {
                self.fluxer.follow.clear();
                self.act(client.set_follow(None))
            }
            FluxerMsg::Instance(value) => {
                self.fluxer.instance = value;
                Task::none()
            }
            FluxerMsg::Gateway(value) => {
                self.fluxer.gateway = value;
                Task::none()
            }
            FluxerMsg::SaveAddress => {
                let (instance, gateway) =
                    (self.fluxer.instance.clone(), self.fluxer.gateway.clone());
                self.act(client.set_address(instance, gateway))
            }
            FluxerMsg::Community(id) => {
                if self.fluxer.community.as_ref() != Some(&id) {
                    self.fluxer.community = Some(id);
                    self.fluxer.members = None;
                    self.fluxer.members_error = None;
                    self.fluxer.member_search.clear();
                }
                Task::none()
            }
            FluxerMsg::ReadMembers => {
                // With one community the page shows it picked already.
                let only = self.data.as_ref().and_then(|d| {
                    let all = &d.fluxer.bot.communities;
                    (all.len() == 1).then(|| all[0].id.clone())
                });
                let Some(id) = self.fluxer.community.clone().or(only) else {
                    return Task::none();
                };
                self.fluxer.community = Some(id.clone());
                self.fluxer.reading_members = true;
                self.fluxer.members_error = None;
                Task::perform(client.community_members(id.clone()), move |result| {
                    Message::Fluxer(FluxerMsg::Members(id.clone(), result))
                })
            }
            FluxerMsg::Members(id, result) => {
                // A list for a community picked away from meanwhile is dropped.
                if self.fluxer.community.as_ref() == Some(&id) {
                    self.fluxer.reading_members = false;
                    match result {
                        Ok(members) => self.fluxer.members = Some(members),
                        Err(e) => self.fluxer.members_error = Some(e),
                    }
                }
                Task::none()
            }
            FluxerMsg::MemberSearch(value) => {
                self.fluxer.member_search = value.chars().take(64).collect();
                Task::none()
            }
        }
    }
}
