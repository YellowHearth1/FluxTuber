//! Collabs with other FluxTubers, as the server's `/api/collab` shows them.

use serde::Deserialize;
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

    /// A new collab link for another host; shown once.
    pub async fn make_collab_link(self) -> Result<String, ApiError> {
        self.post::<Made>("/api/collab/invites", json!({}))
            .await
            .map(|m| m.link)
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
