//! Collabs with other FluxTubers, as the server's `/api/collab` shows them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ApiError, Client, RoomSettings};

/// A path segment for a room key, `ed25519:…`.
fn segment(key: &str) -> String {
    key.replace(':', "%3A")
}

/// A collab link this host made, while it works.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CollabInviteView {
    pub id: String,
    pub expires_at: u64,
}

/// Another room linked with this one, or asking to be.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LinkView {
    pub key: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    /// This host said yes.
    #[serde(default)]
    pub approved: bool,
    /// Effects from that room's viewers play here too.
    #[serde(default)]
    pub effects: bool,
    #[serde(default)]
    pub connected: bool,
    /// `waiting`, `broken`, `unknown`, `unreachable`, …
    #[serde(default)]
    pub error: Option<String>,
    /// Names of the people that room shows here now.
    #[serde(default)]
    pub people: Vec<String>,
}

/// This room's side of collabs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct CollabView {
    /// The name other hosts see.
    #[serde(default)]
    pub name: String,
    /// The name the host wrote; empty for the address.
    #[serde(default)]
    pub chosen_name: String,
    #[serde(default)]
    pub fingerprint: String,
    /// The public door is open, so collab links can be made here.
    #[serde(default)]
    pub door: bool,
    #[serde(default)]
    pub invites: Vec<CollabInviteView>,
    #[serde(default)]
    pub links: Vec<LinkView>,
    /// This host's own people shown in linked rooms, by their Fluxer ID on the list.
    #[serde(default)]
    pub shared: Vec<String>,
    /// Collabs by key, with no domain; off on an older server.
    #[serde(default)]
    pub p2p: P2pView,
}

/// Which relays a collab by key may go through.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum P2pMode {
    #[default]
    Off,
    Direct,
    Public,
    Own,
}

impl P2pMode {
    pub const ALL: [P2pMode; 4] = [Self::Public, Self::Own, Self::Direct, Self::Off];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct P2pSettings {
    pub mode: P2pMode,
    pub relay: String,
    pub port: u16,
    pub hints: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct P2pStatus {
    pub running: bool,
    /// This room's direct-connection key, while running.
    pub id: Option<String>,
    pub relay: Option<String>,
    pub relay_connected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct P2pView {
    pub settings: P2pSettings,
    pub status: P2pStatus,
}

/// What another room's door says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RoomLook {
    pub name: String,
    pub key: String,
    pub fingerprint: String,
    pub address: String,
}

#[derive(Deserialize)]
struct Made {
    link: String,
}

impl Client {
    pub async fn collab(self) -> Result<CollabView, ApiError> {
        self.get::<CollabView>("/api/collab").await
    }

    /// A new collab link for another host; shown once. `by_key`: one that needs no domain.
    pub async fn make_collab_link(self, by_key: bool) -> Result<String, ApiError> {
        self.post::<Made>("/api/collab/invites", json!({ "by_key": by_key }))
            .await
            .map(|m| m.link)
    }

    /// Saves how collabs by key connect.
    pub async fn set_p2p(self, settings: P2pSettings) -> Result<(), ApiError> {
        self.put::<Value>("/api/p2p", json!(settings))
            .await
            .map(|_| ())
    }

    pub async fn look_collab(self, link: String) -> Result<RoomLook, ApiError> {
        self.post::<RoomLook>("/api/collab/look", json!({ "link": link }))
            .await
    }

    /// Links with the room that was looked up, if its key is still `key`.
    pub async fn join_collab(self, link: String, key: String) -> Result<(), ApiError> {
        self.post::<Value>("/api/collab/join", json!({ "link": link, "key": key }))
            .await
            .map(|_| ())
    }

    pub async fn approve_collab(self, key: String) -> Result<(), ApiError> {
        let path = format!("/api/collab/links/{}/approve", segment(&key));
        self.post::<Value>(&path, json!({})).await.map(|_| ())
    }

    /// Breaks a link, or says no to one that asks.
    pub async fn break_collab(self, key: String) -> Result<(), ApiError> {
        let url = format!("{}/api/collab/links/{}", self.base, segment(&key));
        Self::reply::<Value>(self.http.delete(url).send().await)
            .await
            .map(|_| ())
    }

    /// Keeps one of that room's people off this stream, or shows them again.
    pub async fn collab_hide(
        self,
        key: String,
        person: String,
        hidden: bool,
    ) -> Result<(), ApiError> {
        let url = format!("{}/api/collab/links/{}/hidden", self.base, segment(&key));
        let body = json!({ "person": person, "hidden": hidden });
        Self::reply::<Value>(self.http.put(url).json(&body).send().await)
            .await
            .map(|_| ())
    }

    /// Shows one of that room's people with one of this server's own avatars (`Some`), or with
    /// theirs again.
    pub async fn collab_own_avatar(
        self,
        key: String,
        person: String,
        avatar: Option<String>,
    ) -> Result<(), ApiError> {
        let url = format!("{}/api/collab/links/{}/avatar", self.base, segment(&key));
        let body = json!({ "person": person, "avatar": avatar });
        Self::reply::<Value>(self.http.put(url).json(&body).send().await)
            .await
            .map(|_| ())
    }

    /// Lets effects from that room's viewers play here, or stops it.
    pub async fn collab_effects(self, key: String, on: bool) -> Result<(), ApiError> {
        let url = format!("{}/api/collab/links/{}/effects", self.base, segment(&key));
        Self::reply::<Value>(self.http.put(url).json(&json!({ "on": on })).send().await)
            .await
            .map(|_| ())
    }

    /// Shows one of this host's own people in linked rooms, or stops.
    pub async fn share_collab(self, id: String, on: bool) -> Result<(), ApiError> {
        self.put::<Value>("/api/collab/share", json!({ "id": id, "on": on }))
            .await
            .map(|_| ())
    }

    /// Saves the room's name for collabs with the rest of the host's choices.
    pub async fn set_room_name(self, settings: RoomSettings, name: String) -> Result<(), ApiError> {
        let body = json!({
            "review_avatars": settings.review_avatars,
            "max_members": settings.max_members,
            "guest_mics": settings.guest_mics,
            "name": name,
        });
        self.put::<Value>("/api/room/settings", body)
            .await
            .map(|_| ())
    }
}
