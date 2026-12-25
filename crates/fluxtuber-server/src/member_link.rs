//! This FluxTuber as a guest in a friend's room (docs/instance-voice/DESIGN.md §5.3, §6.2):
//! it pairs with the friend's public door once and then sends the friend whether the streamer
//! talks into the microphone in the program, and how loud. No sound leaves the computer.
//!
//! The device token the friend's door hands out is kept in `member-link.json`, readable only by
//! the owner; the API and the logs never show it.

mod link;
mod pair;
mod socket;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::http::AppState;
use crate::library::LibraryError;
use crate::store::{read_json, write_json};

pub use link::Link;

/// What is kept between runs.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Saved {
    /// The friend's door, like `https://tuber.example`.
    base: String,
    token: String,
    /// Who this FluxTuber talks as there.
    person: String,
}

/// How the link to a friend's room stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkState {
    /// Not paired with any room.
    #[default]
    Off,
    /// Waiting for the streamer to compare the code in the browser.
    Pairing {
        code: String,
        sign_in_url: String,
    },
    Connecting,
    Connected,
    /// Stopped; `error` says why, as a short code for the window to word.
    Failed {
        error: String,
    },
}

/// The link, for the settings window.
#[derive(Debug, Clone, Serialize)]
pub struct View {
    /// The friend's door, once paired or while pairing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    #[serde(flatten)]
    pub state: LinkState,
}

/// A link to one friend's room.
#[derive(Default)]
pub struct MemberLink {
    path: Option<PathBuf>,
    saved: Mutex<Option<Saved>>,
    /// The door being paired with, before there is a token.
    pairing: Mutex<Option<String>>,
    state: Mutex<LinkState>,
    task: Mutex<Option<AbortHandle>>,
}

impl std::fmt::Debug for MemberLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemberLink")
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl MemberLink {
    /// Reads the saved link from the data folder.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let path = dir.join("member-link.json");
        let saved: Option<Saved> = read_json(&path)?;
        Ok(Self {
            path: Some(path),
            saved: Mutex::new(saved.filter(|s| !s.token.is_empty())),
            ..Self::default()
        })
    }

    pub fn state(&self) -> LinkState {
        lock(&self.state).clone()
    }

    fn set_state(&self, state: LinkState) {
        *lock(&self.state) = state;
    }

    pub fn view(&self) -> View {
        let saved = lock(&self.saved).clone();
        View {
            room: saved
                .as_ref()
                .map(|s| s.base.clone())
                .or_else(|| lock(&self.pairing).clone()),
            person: saved.map(|s| s.person),
            state: self.state(),
        }
    }

    fn save(&self, saved: Option<Saved>) -> Result<(), LibraryError> {
        if let Some(path) = &self.path {
            write_json(path, &saved, true)?;
        }
        *lock(&self.saved) = saved;
        Ok(())
    }

    fn replace_task(&self, task: Option<AbortHandle>) {
        if let Some(old) = std::mem::replace(&mut *lock(&self.task), task) {
            old.abort();
        }
    }
}

/// Connects to the saved room, if there is one; at start.
pub fn resume(state: &Arc<AppState>) {
    let Some(saved) = lock(&state.member_link.saved).clone() else {
        return;
    };
    let task = tokio::spawn(socket::run(state.clone(), saved));
    state.member_link.replace_task(Some(task.abort_handle()));
}

/// Starts pairing with the room behind `link`; the answer holds the code to compare.
pub async fn pair(state: &Arc<AppState>, link: Link, device_name: &str) -> Result<View, String> {
    let link_state = &state.member_link;
    link_state.replace_task(None);
    let started = pair::start(&link, device_name).await?;
    *lock(&link_state.pairing) = Some(link.base.clone());
    link_state.set_state(LinkState::Pairing {
        code: started.code.clone(),
        sign_in_url: started.sign_in_url.clone(),
    });
    let task = tokio::spawn(pair::wait(state.clone(), link, started));
    link_state.replace_task(Some(task.abort_handle()));
    Ok(link_state.view())
}

/// Leaves the room on this computer: stops and forgets the token.
pub fn forget(state: &AppState) -> Result<(), LibraryError> {
    let link = &state.member_link;
    link.replace_task(None);
    *lock(&link.pairing) = None;
    link.set_state(LinkState::Off);
    link.save(None)
}

/// Ends the link with a reason, forgetting the token when the room no longer takes it.
fn stop(state: &AppState, error: &str, forget_token: bool) {
    let link = &state.member_link;
    if forget_token && let Err(e) = link.save(None) {
        tracing::warn!("could not forget the room's device token: {e}");
    }
    *lock(&link.pairing) = None;
    link.set_state(LinkState::Failed {
        error: error.to_owned(),
    });
}

/// The computer's name, for the friend's list of programs.
pub fn device_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "FluxTuber".to_owned())
}
