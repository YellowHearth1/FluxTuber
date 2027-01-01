//! People that linked rooms show on this stream, as `/api/state` lists them.

use serde::Deserialize;

use super::Participant;

#[derive(Deserialize)]
pub(super) struct Listed {
    #[serde(flatten)]
    pub(super) person: Participant,
    #[serde(default)]
    pub(super) via: Option<String>,
    /// For someone from a linked room: the link's key and their full id there.
    #[serde(default)]
    pub(super) link: String,
    #[serde(default, rename = "person")]
    pub(super) person_id: Option<String>,
    /// For someone from a linked room: the host's own avatar shown for them instead of theirs.
    #[serde(default)]
    pub(super) own_avatar: Option<String>,
}

/// Someone a linked room shows on this stream; not on this server's own list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedPerson {
    /// How this stream's list writes them, as scene layouts and the overlay do.
    pub id: String,
    pub display_name: String,
    /// Their avatar's id in this server's library.
    pub avatar: String,
    /// The linked room's name.
    pub via: String,
    /// The link's key.
    pub link: String,
    /// Their full id in that room.
    pub person: String,
    /// Shown on this stream.
    pub visible: bool,
    /// One of this server's own avatars shown for them instead of the one their room sends.
    pub own_avatar: Option<String>,
}
