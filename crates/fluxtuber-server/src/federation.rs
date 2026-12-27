//! Collabs between two FluxTubers (docs/instance-voice/DESIGN.md §7). The host who got a collab
//! link dials the other room's door at `/fed/ws`; both sides sign the handshake with their
//! instance keys, and nothing else flows until the dialled side's host approved the link.
//!
//! Frames, JSON with `t`, at most [`MAX_FRAME`] bytes:
//!
//! | from | frame |
//! |---|---|
//! | dialler | `{"t":"hello", "hello":{…}, "sig":"…"}` first |
//! | dialled | `{"t":"welcome", "key":"…", "sig":"…"}` then `{"t":"status","state":"waiting"}` and close, or `{"t":"status","state":"linked"}` |
//! | dialled | by key only: `{"t":"bind","sig":"…"}` right after the welcome |
//! | dialled | `{"t":"refused","why":"unknown"}` for a key and invite it does not know |
//! | both | `{"t":"ping"}`, `{"t":"bye"}` when a host breaks the link |

mod accept;
mod dial;
pub mod people;
mod relay;
mod session;
mod wire;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fluxtuber_room::fed::{Identity, Nonces};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::http::AppState;
use crate::library::LibraryError;

pub(crate) use accept::{serve, socket};
pub use dial::{Look, look};
pub(crate) use wire::from_quic as quic_pipe;

/// Longest frame taken.
pub const MAX_FRAME: usize = 64 * 1024;

/// How a link's socket stands, for the window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Live {
    pub connected: bool,
    /// Why it is down, as a short code: `waiting` for the other host, `broken`, `unreachable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Frames of the collab socket.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Frame {
    Hello(fluxtuber_room::fed::SignedHello),
    Welcome(fluxtuber_room::fed::Welcome),
    /// After the welcome on a connection by key: the room's signature over its
    /// direct-connection key.
    Bind {
        sig: String,
    },
    Status {
        state: String,
    },
    Refused {
        why: String,
    },
    Ping,
    Bye,
    Roster {
        people: Vec<people::Person>,
    },
    Sp {
        person: String,
        on: bool,
        #[serde(default)]
        lv: u8,
    },
    Want {
        avatar: String,
    },
    Effect {
        person: String,
        play: relay::EffectPlay,
    },
    Mood {
        person: String,
        #[serde(flatten)]
        mood: crate::moods::Mood,
    },
    MoodAsk {
        person: String,
        action: fluxtuber_redeems::MoodAction,
    },
}

impl Frame {
    fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// This FluxTuber's collabs at run time; what is kept is in the room (`links`).
pub struct Collab {
    pub identity: Identity,
    nonces: Mutex<Nonces>,
    live: Mutex<HashMap<String, Live>>,
    /// Collab invites to send on the first dial, by the other room's key; only in memory.
    invites: Mutex<HashMap<String, String>>,
    tasks: Mutex<HashMap<String, AbortHandle>>,
    /// The people each linked room shows here now, by its key.
    remote: Mutex<HashMap<String, Vec<people::Remote>>>,
}

impl std::fmt::Debug for Collab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collab")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

/// A key only for tests and for a server without a data folder.
impl Default for Collab {
    fn default() -> Self {
        let identity = crate::instance::new().unwrap_or_else(|_| Identity::from_secret([1; 32]));
        Self::with(identity)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Collab {
    fn with(identity: Identity) -> Self {
        Self {
            identity,
            nonces: Mutex::default(),
            live: Mutex::default(),
            invites: Mutex::default(),
            tasks: Mutex::default(),
            remote: Mutex::default(),
        }
    }

    /// Everyone the linked rooms show here, with the room each came through.
    pub fn remote_people(&self) -> Vec<(String, people::Remote)> {
        lock(&self.remote)
            .iter()
            .flat_map(|(key, list)| list.iter().map(move |r| (key.clone(), r.clone())))
            .collect()
    }

    /// The instance key from the data folder, made on first start.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        Ok(Self::with(crate::instance::open(dir)?))
    }

    pub fn live(&self, key: &str) -> Live {
        lock(&self.live).get(key).cloned().unwrap_or_default()
    }

    fn set_live(&self, key: &str, live: Live) {
        lock(&self.live).insert(key.to_owned(), live);
    }

    fn fresh_nonce(&self, nonce: &str, now: u64) -> bool {
        lock(&self.nonces).fresh(nonce, now)
    }
}

/// What the other room is called here: the host's name for it, or its address.
pub fn room_name(state: &AppState) -> String {
    let name = state.room.read(|r| r.settings.name.clone());
    if name.is_empty() {
        state
            .public_host
            .clone()
            .unwrap_or_else(|| "FluxTuber".into())
    } else {
        name
    }
}

/// Avatars kept for linked rooms are a cache: none is kept across a restart, since the rooms
/// send their lists again when they connect.
async fn drop_cached_avatars(state: &AppState, keep: &[String]) {
    let mut library = state.library.write().await;
    let cached: Vec<String> = library
        .avatars()
        .into_iter()
        .map(|a| a.id)
        .filter(|id| id.starts_with(people::LINKED_PREFIX) && !keep.contains(id))
        .collect();
    for id in cached {
        if let Err(e) = library.remove_avatar(&id) {
            tracing::warn!("could not drop a linked room's avatar: {e}");
        }
    }
}

/// Starts dialling every approved link this side keeps up; at start.
pub async fn start(state: &Arc<AppState>) {
    drop_cached_avatars(state, &[]).await;
    let keys: Vec<String> = state.room.read(|r| {
        r.links
            .iter()
            .filter(|l| l.approved && l.we_dial())
            .map(|l| l.key.clone())
            .collect()
    });
    for key in keys {
        dial_now(state, &key, None);
    }
}

/// Starts the diallers of links by key again, after the connection by key started again.
pub fn redial_by_key(state: &Arc<AppState>) {
    let keys: Vec<String> = state.room.read(|r| {
        r.links
            .iter()
            .filter(|l| l.approved && l.we_dial() && l.p2p.is_some())
            .map(|l| l.key.clone())
            .collect()
    });
    for key in keys {
        // An invite not yet used stays for the next hello.
        dial_now(state, &key, None);
    }
}

/// (Re)starts the dialler for `key`, carrying `invite` on the first hello.
pub fn dial_now(state: &Arc<AppState>, key: &str, invite: Option<String>) {
    let collab = &state.collab;
    if let Some(token) = invite {
        lock(&collab.invites).insert(key.to_owned(), token);
    }
    let task = tokio::spawn(dial::run(state.clone(), key.to_owned()));
    if let Some(old) = lock(&collab.tasks).insert(key.to_owned(), task.abort_handle()) {
        old.abort();
    }
}

/// Stops the dialler for `key` and forgets how it stood; the room's record is the caller's.
pub fn forget(state: &AppState, key: &str) {
    let collab = &state.collab;
    if let Some(task) = lock(&collab.tasks).remove(key) {
        task.abort();
    }
    lock(&collab.invites).remove(key);
    lock(&collab.live).remove(key);
    lock(&collab.remote).remove(key);
}

/// After a link is broken: its people go, and so do avatars no other link shows.
pub async fn forget_avatars(state: &AppState) {
    let keep: Vec<String> = state
        .collab
        .remote_people()
        .into_iter()
        .filter_map(|(_, r)| r.avatar)
        .collect();
    drop_cached_avatars(state, &keep).await;
    state.hub.roster_changed();
}
