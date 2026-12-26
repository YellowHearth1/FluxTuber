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
//! | `{"t":"effect","person","play":{…}}` | an effect played on a person both rooms show (`relay.rs`) |
//! | `{"t":"mood","person","expression"?,"toggles"?}` | one of this side's people looks so now |
//! | `{"t":"mood_ask","person","action":{…}}` | the other stream's viewers ask to change one of this side's people |
//! | binary: SHA-256 (32 bytes), whole length and start (4 bytes each), up to 60 KiB of the file | a piece of an avatar asked for |

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use fluxtuber_room::sha256::sha256_hex;
use tokio::sync::broadcast;

use super::people::{self, Ours, Remote, cached_id};
use super::wire::{MAX_BINARY, Pipe, Wire};

/// An avatar file arriving in pieces.
struct Arriving {
    sha: String,
    total: usize,
    bytes: Vec<u8>,
}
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
    /// The avatar file arriving now, one at a time.
    arriving: Option<Arriving>,
    relay: super::relay::Relay,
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
            self.state.hub.set_mood(&r.id, Default::default());
            self.state.hub.own_says(&r.id, false);
            self.state.hub.own_mic(&r.id, false);
            self.state.hub.set_linked_on(&r.id, false);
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
            self.state.hub.set_mood(&gone.id, Default::default());
            self.state.hub.own_says(&gone.id, false);
            self.state.hub.own_mic(&gone.id, false);
            self.state.hub.set_linked_on(&gone.id, false);
        }
        for came in new
            .iter()
            .filter(|n| !self.theirs.iter().any(|r| r.id == n.id))
        {
            self.state.hub.own_mic(&came.id, true);
            self.state.hub.set_linked_on(&came.id, true);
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

    /// One piece of an avatar file; the file is taken once its last piece came.
    async fn piece_in(&mut self, message: &[u8]) {
        let Some((sha, total, at, bytes)) = super::wire::piece(message) else {
            return;
        };
        if !self.wanted.contains(&sha) || total > crate::guest_avatars::MAX_GUEST_AVATAR_BYTES {
            return;
        }
        if at == 0 {
            self.arriving = Some(Arriving {
                sha: sha.clone(),
                total,
                bytes: Vec::with_capacity(total),
            });
        }
        let Some(a) = self
            .arriving
            .as_mut()
            .filter(|a| a.sha == sha && a.total == total && a.bytes.len() == at)
        else {
            self.arriving = None;
            return;
        };
        if at + bytes.len() > total {
            self.arriving = None;
            return;
        }
        a.bytes.extend_from_slice(bytes);
        if a.bytes.len() == total
            && let Some(done) = self.arriving.take()
        {
            self.avatar_in(&done.sha, done.bytes).await;
        }
    }

    async fn avatar_in(&mut self, sha: &str, file: Vec<u8>) {
        if !self.wanted.remove(sha) || sha256_hex(&file) != sha {
            return;
        }
        let sha = sha.to_owned();
        if self.cached + file.len() > CACHE_BYTES {
            tracing::warn!("a linked room sent more avatars than are kept; the rest wait");
            return;
        }
        self.cached += file.len();
        let Ok((checked, _)) = crate::guest_avatars::check(file).await else {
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
        if sha256_hex(&file) != sha || file.len() > crate::guest_avatars::MAX_GUEST_AVATAR_BYTES {
            return true;
        }
        for message in super::wire::pieces(&file) {
            if pipe.tx.send(Wire::Binary(message)).await.is_err() {
                return false;
            }
        }
        true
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
            Ok(Frame::Mood { person, mood }) => {
                super::relay::Relay::mood_in(self.state, &person, mood, &self.theirs);
                true
            }
            Ok(Frame::MoodAsk { person, action }) => {
                self.relay
                    .mood_ask_in(self.state, self.key, &person, action, &self.ours)
                    .await;
                true
            }
            Ok(Frame::Effect { person, play }) => {
                self.relay.take(
                    self.state,
                    self.key,
                    &person,
                    play,
                    &self.ours,
                    &self.theirs,
                );
                true
            }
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
        arriving: None,
        relay: Default::default(),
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
        for frame in super::relay::moods_of(state, &s.ours) {
            if !send(&pipe, &frame).await {
                break 'session Ended::Lost;
            }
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
                        if now.people != s.ours.people {
                            if !send(&pipe, &Frame::Roster { people: now.people.clone() }).await {
                                break 'session Ended::Lost;
                            }
                            for frame in super::relay::moods_of(state, &now) {
                                if !send(&pipe, &frame).await {
                                    break 'session Ended::Lost;
                                }
                            }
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
                    // Who is in voice here decides who the other room shows.
                    Ok(Event::Roster | Event::Room | Event::Presence(_)) => {
                        dirty.get_or_insert_with(tokio::time::Instant::now);
                    }
                    Ok(event) => {
                        let frame = s
                            .sp_out(&event)
                            .or_else(|| s.relay.out(&event, &s.ours, &s.theirs));
                        if let Some(frame) = frame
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
                            s.piece_in(&bytes).await;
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
