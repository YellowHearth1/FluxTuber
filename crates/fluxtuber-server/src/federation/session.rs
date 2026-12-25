//! A linked collab socket, the same on both sides: each sends its shared people and their
//! talking, and asks for the avatars it does not have yet (docs/instance-voice/DESIGN.md §7.3).
//!
//! Frames besides those in `federation.rs`:
//!
//! | frame | meaning |
//! |---|---|
//! | `{"t":"roster","people":[{"person","name","avatar"}]}` | this side's shared people; on connect and on change |
//! | `{"t":"sp","person","on","lv"}` | one shared person talks or stops; `lv` 0 to 15 |
//! | `{"t":"want","avatar":"<sha256>"}` | send that avatar file |
//! | binary: 32 bytes of SHA-256, then the file | an avatar asked for |

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use fluxtuber_room::sha256::{sha256, sha256_hex};
use tokio::sync::broadcast;

use super::people::{self, Ours, Remote, cached_id};
use super::wire::{MAX_BINARY, Pipe, Wire};
use super::{Frame, MAX_FRAME, lock};
use crate::http::AppState;
use crate::hub::Event;

const RECHECK: Duration = Duration::from_secs(5);
const PING: Duration = Duration::from_secs(20);
/// A side that says nothing for this long is gone; both ping every 20 seconds.
const IDLE: Duration = Duration::from_secs(60);
/// Most talk frames taken in a second; more are dropped.
const SP_PER_SECOND: u32 = 200;
/// Most avatar bytes one link may leave here in a session.
const CACHE_BYTES: usize = 200 * 1024 * 1024;
/// How long changes to the stream list wait before the roster goes out again.
const SETTLE: Duration = Duration::from_secs(1);

/// Why a linked session ended.
pub enum Ended {
    /// This host broke the link.
    Gone,
    /// The other host broke it.
    Broken,
    /// The socket dropped.
    Lost,
}

async fn send(pipe: &Pipe, frame: &Frame) -> bool {
    pipe.tx.send(Wire::Text(frame.text())).await.is_ok()
}

fn step(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 15.0).round() as u8
}

/// One session's own state.
struct Session<'a> {
    state: &'a Arc<AppState>,
    key: &'a str,
    ours: Ours,
    theirs: Vec<Remote>,
    wanted: HashSet<String>,
    sp_second: (u64, u32),
    /// Avatar bytes this link left here.
    cached: usize,
}

impl Session<'_> {
    fn show(&self) {
        let hub = &self.state.hub;
        lock(&self.state.collab.remote).insert(self.key.to_owned(), self.theirs.clone());
        hub.roster_changed();
    }

    /// Takes the other side's people off this stream.
    fn clear(&mut self) {
        for r in self.theirs.drain(..) {
            self.state.hub.own_says(&r.id, false);
            self.state.hub.own_mic(&r.id, false);
        }
        lock(&self.state.collab.remote).remove(self.key);
        self.state.hub.roster_changed();
    }

    async fn roster_in(&mut self, pipe: &Pipe, list: Vec<people::Person>) -> bool {
        let new = people::theirs(self.state, list).await;
        for gone in self
            .theirs
            .iter()
            .filter(|r| !new.iter().any(|n| n.id == r.id))
        {
            self.state.hub.own_says(&gone.id, false);
            self.state.hub.own_mic(&gone.id, false);
        }
        for came in new
            .iter()
            .filter(|n| !self.theirs.iter().any(|r| r.id == n.id))
        {
            self.state.hub.own_mic(&came.id, true);
        }
        for r in new.iter().filter(|r| r.avatar.is_none()) {
            if self.wanted.insert(r.sha.clone())
                && !send(
                    pipe,
                    &Frame::Want {
                        avatar: r.sha.clone(),
                    },
                )
                .await
            {
                return false;
            }
        }
        self.theirs = new;
        self.show();
        true
    }

    async fn avatar_in(&mut self, bytes: Vec<u8>) {
        if bytes.len() < 32 {
            return;
        }
        let (head, file) = bytes.split_at(32);
        let sha: String = head.iter().map(|b| format!("{b:02x}")).collect();
        if !self.wanted.remove(&sha) || sha256(file) != *head {
            return;
        }
        if self.cached + file.len() > CACHE_BYTES {
            tracing::warn!("a linked room sent more avatars than are kept; the rest wait");
            return;
        }
        self.cached += file.len();
        let Ok((checked, _)) = crate::guest_avatars::check(file.to_vec()).await else {
            tracing::warn!("a linked room sent an avatar that is not one");
            return;
        };
        let id = cached_id(&sha);
        if let Err(e) = self.state.library.write().await.store_as(&id, &checked) {
            tracing::warn!("could not keep a linked room's avatar: {e}");
            return;
        }
        for r in self.theirs.iter_mut().filter(|r| r.sha == sha) {
            r.avatar = Some(id.clone());
        }
        self.show();
    }

    fn sp_in(&mut self, person: &str, on: bool, lv: u8) {
        let second = crate::room::now();
        if self.sp_second.0 != second {
            self.sp_second = (second, 0);
        }
        self.sp_second.1 += 1;
        if self.sp_second.1 > SP_PER_SECOND {
            return;
        }
        let Some(r) = self.theirs.iter().find(|r| r.person == person) else {
            return;
        };
        self.state.hub.own_says(&r.id, on);
        if on && lv > 0 {
            self.state
                .hub
                .own_level(&r.id, f32::from(lv.min(15)) / 15.0);
        }
    }

    async fn want_in(&self, pipe: &Pipe, sha: &str) -> bool {
        let Some(id) = self.ours.avatars.get(sha) else {
            return true;
        };
        let Some(file) = people::avatar_bytes(self.state, id).await else {
            return true;
        };
        if sha256_hex(&file) != sha || file.len() + 32 > MAX_BINARY {
            return true;
        }
        let mut message = sha256(&file).to_vec();
        message.extend_from_slice(&file);
        pipe.tx.send(Wire::Binary(message)).await.is_ok()
    }

    /// One text frame from the other side; `Some` when the session ends with it.
    async fn text_in(&mut self, pipe: &Pipe, text: &str) -> Option<Ended> {
        let ok = match serde_json::from_str::<Frame>(text) {
            Ok(Frame::Bye) => return Some(Ended::Broken),
            Ok(Frame::Roster { people }) => self.roster_in(pipe, people).await,
            Ok(Frame::Sp { person, on, lv }) => {
                self.sp_in(&person, on, lv);
                true
            }
            Ok(Frame::Want { avatar }) => self.want_in(pipe, &avatar).await,
            _ => true,
        };
        (!ok).then_some(Ended::Lost)
    }

    /// A hub event about this side's own people becomes a talk frame.
    fn sp_out(&self, event: &Event) -> Option<Frame> {
        let (id, on, lv) = match event {
            Event::Speaking {
                fluxer_user_id,
                speaking,
            } => (fluxer_user_id, *speaking, 0),
            Event::Level {
                fluxer_user_id,
                level,
            } => (fluxer_user_id, true, step(*level)),
            _ => return None,
        };
        let person = self.ours.ids.get(id)?.clone();
        Some(Frame::Sp { person, on, lv })
    }
}

/// Runs the linked socket until it ends.
pub async fn run(state: &Arc<AppState>, key: &str, mut pipe: Pipe) -> Ended {
    let mut events = state.hub.subscribe();
    let mut s = Session {
        state,
        key,
        ours: people::ours(state).await,
        theirs: Vec::new(),
        wanted: HashSet::new(),
        sp_second: (0, 0),
        cached: 0,
    };
    let ended = 'session: {
        if !send(
            &pipe,
            &Frame::Roster {
                people: s.ours.people.clone(),
            },
        )
        .await
        {
            break 'session Ended::Lost;
        }
        let mut recheck = tokio::time::interval(RECHECK);
        let mut ping = tokio::time::interval(PING);
        let mut dirty: Option<tokio::time::Instant> = None;
        let mut heard = tokio::time::Instant::now();
        loop {
            tokio::select! {
                _ = recheck.tick() => {
                    if state.room.read(|r| r.linked(key).is_none_or(|l| !l.approved)) {
                        let _ = send(&pipe, &Frame::Bye).await;
                        break 'session Ended::Gone;
                    }
                    if heard.elapsed() > IDLE {
                        break 'session Ended::Lost;
                    }
                    if dirty.is_some_and(|at| at.elapsed() >= SETTLE) {
                        dirty = None;
                        let now = people::ours(state).await;
                        if now.people != s.ours.people
                            && !send(&pipe, &Frame::Roster { people: now.people.clone() }).await
                        {
                            break 'session Ended::Lost;
                        }
                        s.ours = now;
                    }
                }
                _ = ping.tick() => {
                    if !send(&pipe, &Frame::Ping).await {
                        break 'session Ended::Lost;
                    }
                }
                event = events.recv() => match event {
                    Ok(Event::Roster | Event::Room) => {
                        dirty.get_or_insert_with(tokio::time::Instant::now);
                    }
                    Ok(event) => {
                        if let Some(frame) = s.sp_out(&event)
                            && !send(&pipe, &frame).await
                        {
                            break 'session Ended::Lost;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break 'session Ended::Lost,
                },
                wire = pipe.rx.recv() => {
                    heard = tokio::time::Instant::now();
                    match wire {
                        Some(Wire::Text(text)) if text.len() <= MAX_FRAME => {
                            if let Some(ended) = s.text_in(&pipe, &text).await {
                                break 'session ended;
                            }
                        }
                        Some(Wire::Binary(bytes)) if bytes.len() <= MAX_BINARY => {
                            s.avatar_in(bytes).await;
                        }
                        Some(_) => {}
                        None => break 'session Ended::Lost,
                    }
                }
            }
        }
    };
    s.clear();
    ended
}
