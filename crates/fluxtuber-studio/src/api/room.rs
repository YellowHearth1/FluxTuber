//! The host's room for friends (docs/instance-voice/DESIGN.md §5): invites, people waiting,
//! members and bans, as the server's `/api/room` shows them.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, Client};

/// The public door friends come in by.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Door {
    /// FluxTuber was started with a public door.
    #[serde(default)]
    pub open: bool,
    /// The name friends open, from `--public-host`.
    #[serde(default)]
    pub host: Option<String>,
    /// What to register on the Fluxer application.
    #[serde(default)]
    pub redirect_uri: Option<String>,
    /// The bot token and the client secret are both set.
    #[serde(default)]
    pub ready: bool,
    /// The client secret is set.
    #[serde(default)]
    pub has_secret: bool,
    /// `--access` chose the page for everyone, so it can not be changed here.
    #[serde(default)]
    pub door_from_command_line: bool,
    /// The page for everyone of an open or moderated room.
    #[serde(default)]
    pub join_page: Option<String>,
}

/// The host's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct RoomSettings {
    pub review_avatars: bool,
    pub max_members: usize,
    #[serde(default = "yes")]
    pub guest_mics: bool,
    /// The page for everyone, `/join`.
    #[serde(default)]
    pub door: DoorMode,
}

/// Whether the room has a page anyone may sign in on, and what happens to who does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorMode {
    #[default]
    Off,
    Moderated,
    Open,
}

impl DoorMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Moderated, Self::Open];
}

fn yes() -> bool {
    true
}

impl Default for RoomSettings {
    fn default() -> Self {
        Self {
            review_avatars: true,
            max_members: 25,
            guest_mics: true,
            door: DoorMode::Off,
        }
    }
}

/// An invite link; its secret part is shown only once, when it is made.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct InviteView {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub uses_left: Option<u32>,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub auto_approve: bool,
    #[serde(default)]
    pub used: u32,
    /// Someone can still come in with it.
    #[serde(default)]
    pub open: bool,
}

/// Someone who signed in with Fluxer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Guest {
    /// `id@host`.
    pub person: String,
    pub username: String,
    #[serde(default)]
    pub global_name: Option<String>,
    /// The avatar they sent, members only.
    #[serde(default)]
    pub avatar: Option<GuestAvatar>,
}

/// Where a guest's avatar stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    Pending,
    Shown,
    Refused,
}

/// The avatar a guest sent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct GuestAvatar {
    #[serde(default)]
    pub name: String,
    pub review: Review,
}

impl Guest {
    /// The name to show.
    pub fn name(&self) -> &str {
        self.global_name.as_deref().unwrap_or(&self.username)
    }
}

/// Someone the host keeps out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BanView {
    pub person: String,
    #[serde(default)]
    pub name: String,
}

/// Everything about the room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct RoomView {
    #[serde(default)]
    pub door: Door,
    #[serde(default)]
    pub settings: RoomSettings,
    #[serde(default)]
    pub invites: Vec<InviteView>,
    #[serde(default)]
    pub requests: Vec<Guest>,
    #[serde(default)]
    pub members: Vec<Guest>,
    #[serde(default)]
    pub bans: Vec<BanView>,
    /// How many devices of each member talk through their own microphone now, by `id@host`.
    #[serde(default)]
    pub mics: std::collections::BTreeMap<String, usize>,
    /// Members' own FluxTuber programs that talk for them.
    #[serde(default)]
    pub devices: Vec<DeviceView>,
}

/// A member's paired FluxTuber program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct DeviceView {
    pub id: String,
    pub person: String,
    pub name: String,
}

impl RoomView {
    /// People waiting to come in and avatars waiting for a look.
    pub fn waiting(&self) -> usize {
        let avatars = self
            .members
            .iter()
            .filter(|m| {
                m.avatar
                    .as_ref()
                    .is_some_and(|a| a.review == Review::Pending)
            })
            .count();
        self.requests.len() + avatars
    }
}

/// What the host does to one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonAction {
    Approve,
    Deny,
    Kick,
    Ban,
    Unban,
    /// Show the avatar the guest sent.
    ShowAvatar,
    /// Do not take the avatar the guest sent.
    RefuseAvatar,
}

impl PersonAction {
    fn path(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Deny => "deny",
            Self::Kick => "kick",
            Self::Ban => "ban",
            Self::Unban => "unban",
            Self::ShowAvatar => "avatar/show",
            Self::RefuseAvatar => "avatar/refuse",
        }
    }
}

/// A new invite as the host chose it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviteChoice {
    pub label: String,
    /// One sign-in, or any number.
    pub once: bool,
    /// How long it works, in hours.
    pub hours: Option<u64>,
    pub auto_approve: bool,
}

#[derive(Deserialize)]
struct Made {
    link: String,
}

/// A path segment for a person: only `@` needs escaping in `id@host`.
fn segment(person: &str) -> String {
    person.replace('@', "%40")
}

impl Client {
    /// The page where the host looks at the avatar a guest sent.
    pub fn review_url(&self, person: &str) -> String {
        format!("{}/room-review?person={}", self.base, segment(person))
    }

    /// Reads the room.
    pub async fn room(&self) -> Result<RoomView, ApiError> {
        self.get("/api/room").await
    }

    /// Keeps the Fluxer application's client secret on the server.
    pub async fn set_oauth_secret(self, secret: String) -> Result<(), ApiError> {
        self.put::<Value>("/api/room/oauth-secret", json!({ "secret": secret }))
            .await
            .map(|_| ())
    }

    /// Forgets the client secret: nobody can sign in until it is set again.
    pub async fn forget_oauth_secret(self) -> Result<(), ApiError> {
        let url = format!("{}/api/room/oauth-secret", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Makes an invite and returns its link, which is shown only now.
    pub async fn add_invite(self, choice: InviteChoice) -> Result<String, ApiError> {
        let body = json!({
            "label": choice.label,
            "uses": choice.once.then_some(1),
            "hours": choice.hours,
            "auto_approve": choice.auto_approve,
        });
        self.post::<Made>("/api/room/invites", body)
            .await
            .map(|m| m.link)
    }

    /// Takes an invite back.
    /// Takes a member's program back; it can not talk any more.
    pub async fn revoke_device(self, id: String) -> Result<(), ApiError> {
        let url = format!("{}/api/room/devices/{id}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    pub async fn revoke_invite(self, id: String) -> Result<(), ApiError> {
        let url = format!("{}/api/room/invites/{id}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Lets someone in, sends them away, keeps them out or lets them try again.
    pub async fn room_person(self, person: String, action: PersonAction) -> Result<(), ApiError> {
        let path = format!("/api/room/people/{}/{}", segment(&person), action.path());
        self.post::<Value>(&path, json!({})).await.map(|_| ())
    }

    /// Saves the host's choices.
    pub async fn set_room_settings(self, settings: RoomSettings) -> Result<(), ApiError> {
        let body = json!({
            "review_avatars": settings.review_avatars,
            "max_members": settings.max_members,
            "guest_mics": settings.guest_mics,
            "door": settings.door,
        });
        self.put::<Value>("/api/room/settings", body)
            .await
            .map(|_| ())
    }
}
