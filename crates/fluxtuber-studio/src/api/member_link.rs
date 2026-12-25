//! This FluxTuber as a guest in a friend's room, as the server's `/api/member-link` shows it.

use serde::Deserialize;
use serde_json::json;

use super::{ApiError, Client};

/// How the link to a friend's room stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JoinState {
    #[default]
    Off,
    /// Waiting for the streamer to compare the code in the browser.
    Pairing {
        code: String,
        sign_in_url: String,
    },
    Connecting,
    Connected,
    Failed {
        error: String,
    },
}

/// The link to a friend's room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct JoinView {
    /// The friend's address.
    #[serde(default)]
    pub room: Option<String>,
    /// Who this FluxTuber talks as there.
    #[serde(default)]
    pub person: Option<String>,
    #[serde(flatten)]
    pub state: JoinState,
}

impl Client {
    pub async fn member_link(self) -> Result<JoinView, ApiError> {
        self.get::<JoinView>("/api/member-link").await
    }

    /// Starts pairing with the room behind an invite link or address.
    pub async fn join_room(self, link: String) -> Result<JoinView, ApiError> {
        self.post::<JoinView>("/api/member-link", json!({ "link": link }))
            .await
    }

    /// Leaves the friend's room on this computer.
    pub async fn leave_room(self) -> Result<JoinView, ApiError> {
        let url = format!("{}/api/member-link", self.base);
        Self::reply(self.http.delete(url).send().await).await
    }
}
