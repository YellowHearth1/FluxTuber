//! The member list of a community the bot is in (`/api/fluxer/communities/{id}/members`, server
//! fluxer_http.rs), for picking a friend who is not in voice now.

use serde::Deserialize;

use super::{ApiError, Client, Person};

/// A community the bot is in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Community {
    /// Fluxer ID of the community.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// A community's people, without bots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Members {
    /// In Fluxer ID order.
    #[serde(default)]
    pub people: Vec<Person>,
    /// The community is too big; only the first part was read.
    #[serde(default)]
    pub cut: bool,
}

impl Client {
    /// Reads the people of community `id`; the server asks Fluxer with the bot token.
    pub async fn community_members(self, id: String) -> Result<Members, ApiError> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ApiError {
                code: "not_a_member".into(),
                detail: id,
            });
        }
        self.get(&format!("/api/fluxer/communities/{id}/members"))
            .await
    }
}
