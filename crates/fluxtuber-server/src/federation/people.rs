//! Whose people cross a collab link (docs/instance-voice/DESIGN.md §7.4): this side's own
//! people the host chose to share and members who did not say no, never people that came from
//! another link. Their avatars go by the hash of the file.

use std::collections::HashMap;

use fluxtuber_room::sha256::sha256_hex;
use serde::{Deserialize, Serialize};

use crate::http::AppState;

/// Most people one side sends; more are left out.
pub const MAX_PEOPLE: usize = 50;
const MAX_NAME: usize = 64;

/// One shared person, as the roster frame carries them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// `id@host`, the same on both sides.
    pub person: String,
    pub name: String,
    /// SHA-256 of the avatar file, hex.
    pub avatar: String,
}

/// This side's shared people, and how to find their avatars and stream-list ids again.
#[derive(Debug, Default, Clone)]
pub struct Ours {
    pub people: Vec<Person>,
    /// Avatar hash → library id.
    pub avatars: HashMap<String, String>,
    /// Stream-list id → `id@host`.
    pub ids: HashMap<String, String>,
}

/// The bytes of a library avatar as they are sent: the stored file, or for a built-in one the
/// file written from it.
pub async fn avatar_bytes(state: &AppState, id: &str) -> Option<Vec<u8>> {
    let library = state.library.read().await;
    let path = library
        .dir()
        .join("avatars")
        .join(format!("{id}.fluxtuber"));
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(_) => library.export(id).ok(),
    }
}

/// Who this side shares now.
pub async fn ours(state: &AppState) -> Ours {
    let roster = state.library.read().await.roster().to_vec();
    let (shared, members): (Vec<String>, HashMap<String, bool>) = state.room.read(|room| {
        (
            room.shared.clone(),
            room.members
                .iter()
                .map(|m| {
                    (
                        crate::guest_avatars::avatar_id(&m.profile.person),
                        m.share_linked,
                    )
                })
                .collect(),
        )
    });
    // With the bot in a voice channel, this stream shows only who is there, and so does the
    // other room.
    let here = state.hub.presence_here();
    let present = |id: &str| !here.active || here.in_voice.contains(id);
    let mut out = Ours::default();
    for p in roster {
        if out.people.len() >= MAX_PEOPLE || !p.visible || !present(&p.fluxer_user_id) {
            continue;
        }
        let share =
            shared.contains(&p.fluxer_user_id) || members.get(&p.avatar).copied().unwrap_or(false);
        let Some(person) = state.fluxer.full_id(&p.fluxer_user_id).filter(|_| share) else {
            continue;
        };
        let Some(bytes) = avatar_bytes(state, &p.avatar).await else {
            continue;
        };
        let sha = tokio::task::spawn_blocking(move || sha256_hex(&bytes))
            .await
            .unwrap_or_default();
        out.avatars.insert(sha.clone(), p.avatar.clone());
        out.ids.insert(p.fluxer_user_id.clone(), person.clone());
        out.people.push(Person {
            person,
            name: p.display_name.chars().take(MAX_NAME).collect(),
            avatar: sha,
        });
    }
    out
}

/// A person from the other side, as this side shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Remote {
    /// How this side's stream list writes them.
    pub id: String,
    pub person: String,
    pub name: String,
    /// The avatar file's hash.
    pub sha: String,
    /// The library id once the file is here and checked.
    pub avatar: Option<String>,
}

/// How the library ids of linked rooms' avatars start.
pub const LINKED_PREFIX: &str = "linked-";

/// The library id a linked room's avatar is kept under.
pub fn cached_id(sha: &str) -> String {
    format!("{LINKED_PREFIX}{}", &sha[..sha.len().min(16)])
}

fn hex_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The other side's list as this side shows it: checked, people this side has itself left
/// out (the local record wins), avatars already here filled in.
pub async fn theirs(state: &AppState, people: Vec<Person>) -> Vec<Remote> {
    let library = state.library.read().await;
    // Someone this room knows itself, on its list, in its voice channel or in its room, stays
    // this room's: a linked room can not make them talk.
    let mut local: Vec<String> = library
        .roster()
        .iter()
        .map(|p| p.fluxer_user_id.clone())
        .collect();
    local.extend(state.hub.presence_here().in_voice);
    local.extend(state.room.read(|room| {
        room.members
            .iter()
            .filter_map(|m| state.fluxer.stored_id(&m.profile.person))
            .collect::<Vec<_>>()
    }));
    let mut out: Vec<Remote> = Vec::new();
    for p in people.into_iter().take(MAX_PEOPLE) {
        let Some(id) = state.fluxer.stored_id(&p.person) else {
            continue;
        };
        if !hex_hash(&p.avatar) || local.contains(&id) || out.iter().any(|r| r.id == id) {
            continue;
        }
        let cached = cached_id(&p.avatar);
        out.push(Remote {
            avatar: library.avatar(&cached).map(|_| cached),
            person: state.fluxer.full_id(&p.person).unwrap_or(p.person),
            id,
            name: fluxtuber_room::collab::clean_name(&p.name),
            sha: p.avatar,
        });
    }
    out
}
