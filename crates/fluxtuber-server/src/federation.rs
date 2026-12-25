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
//! | dialled | `{"t":"refused","why":"unknown"}` for a key and invite it does not know |
//! | both | `{"t":"ping"}`, `{"t":"bye"}` when a host breaks the link |

mod accept;
mod dial;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use fluxtuber_room::fed::{Identity, Nonces};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::http::AppState;
use crate::library::LibraryError;

pub(crate) use accept::socket;
pub use dial::{Look, look};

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
    Status { state: String },
    Refused { why: String },
    Ping,
    Bye,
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
        }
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

/// Starts dialling every approved link this side keeps up; at start.
pub fn start(state: &Arc<AppState>) {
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
}
