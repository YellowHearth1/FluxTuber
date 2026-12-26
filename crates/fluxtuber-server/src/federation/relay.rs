//! Viewers across a collab link (PLAN §3.5 step 4). What viewers of one stream set off on a
//! person both rooms show also plays on the other stream, but only where that room's host let
//! effects from this link in, and no faster than one every [`PACE`]. Expressions and toggles
//! belong to the room the avatar comes from: it sends them as they change, and a rule on the
//! other stream only asks it, under the same yes and pace.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::Frame;
use super::people::{Ours, Remote};
use crate::http::AppState;
use crate::hub::{Event, Play};
use crate::moods::Mood;

/// Effects from a link play here at most this often; the rest are dropped.
const PACE: Duration = Duration::from_secs(2);
/// How long a play from the link is remembered, so it is not sent back.
const ECHO: Duration = Duration::from_secs(10);
const MAX_TEXT: usize = 200;
const MAX_KNOBS: usize = 32;
/// Most toggles one avatar's state may name when it comes over the link.
const MAX_TOGGLES: usize = 64;

/// Whether a name of an expression or toggle is one an avatar file can hold.
fn name_ok(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// An avatar's state as it came over the link, or `None` for one no file could have.
fn clean_mood(mood: Mood) -> Option<Mood> {
    let expression_ok = mood.expression.as_deref().is_none_or(name_ok);
    let toggles_ok = mood
        .toggles
        .as_ref()
        .is_none_or(|t| t.len() <= MAX_TOGGLES && t.iter().all(|n| name_ok(n)));
    (expression_ok && toggles_ok).then_some(mood)
}

/// The state of this side's shared people that is not as drawn, for a new or changed roster.
pub fn moods_of(state: &AppState, ours: &Ours) -> Vec<Frame> {
    ours.ids
        .iter()
        .filter_map(|(id, person)| {
            let mood = state.hub.mood(id);
            (!mood.is_plain()).then(|| Frame::Mood {
                person: person.clone(),
                mood,
            })
        })
        .collect()
}

/// One play as it crosses the link: the same random numbers, so both streams show the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectPlay {
    pub effect: String,
    #[serde(default)]
    pub viewer: String,
    #[serde(default)]
    pub seed: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hits: BTreeMap<String, Vec<bool>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input: String,
}

impl EffectPlay {
    fn of(play: &Play) -> Self {
        Self {
            effect: play.effect.as_str().to_owned(),
            viewer: play.viewer.clone(),
            seed: play.seed,
            hits: play.hits.clone(),
            params: play.params.clone(),
            input: play.input.clone(),
        }
    }

    /// The play as this side runs it, or `None` for one too big to be real.
    fn play(self) -> Option<Play> {
        let small = self.hits.len() <= MAX_KNOBS
            && self.hits.values().all(|h| h.len() <= MAX_KNOBS)
            && self.params.len() <= MAX_KNOBS
            && self.params.values().all(|v| v.is_finite());
        small.then(|| Play {
            effect: fluxtuber_redeems::EffectId::new(self.effect),
            viewer: fluxtuber_room::collab::clean_name(&self.viewer),
            seed: self.seed,
            hits: self.hits,
            params: self.params,
            input: self
                .input
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TEXT)
                .collect(),
            costume: None,
            // A costume from another stream is put on once and not put back after a reload.
            costume_ms: None,
        })
    }
}

/// What one session remembers about effects.
#[derive(Debug, Default)]
pub struct Relay {
    /// Plays that came over the link lately, by effect, seed and person.
    came: VecDeque<((String, u32, String), Instant)>,
    last_played: Option<Instant>,
}

impl Relay {
    fn forget_old(&mut self) {
        while self.came.front().is_some_and(|(_, at)| at.elapsed() > ECHO) {
            self.came.pop_front();
        }
    }

    /// A play on this stream becomes a frame, when the person is one both rooms show and the
    /// play did not just come from the link; so do this side's people's changed expressions
    /// and toggles, and the other side's people's asked for.
    pub fn out(&mut self, event: &Event, ours: &Ours, theirs: &[Remote]) -> Option<Frame> {
        match event {
            Event::Mood {
                fluxer_user_id,
                mood,
            } => {
                return ours.ids.get(fluxer_user_id).map(|person| Frame::Mood {
                    person: person.clone(),
                    mood: mood.clone(),
                });
            }
            Event::MoodAsk {
                fluxer_user_id,
                action,
            } => {
                let r = theirs.iter().find(|r| r.id == *fluxer_user_id)?;
                return Some(Frame::MoodAsk {
                    person: r.person.clone(),
                    action: action.clone(),
                });
            }
            _ => {}
        }
        let Event::Effect {
            fluxer_user_id,
            play,
            ..
        } = event
        else {
            return None;
        };
        let person = ours.ids.get(fluxer_user_id).cloned().or_else(|| {
            theirs
                .iter()
                .find(|r| r.id == *fluxer_user_id)
                .map(|r| r.person.clone())
        })?;
        self.forget_old();
        let echo = (play.effect.as_str().to_owned(), play.seed, person.clone());
        if self.came.iter().any(|(k, _)| *k == echo) {
            return None;
        }
        Some(Frame::Effect {
            person,
            play: EffectPlay::of(play),
        })
    }

    /// The other side's person changed expression or toggles there: the same here.
    pub fn mood_in(state: &AppState, person: &str, mood: Mood, theirs: &[Remote]) {
        let Some(r) = theirs.iter().find(|r| r.person == person) else {
            return;
        };
        if let Some(mood) = clean_mood(mood) {
            state.hub.set_mood(&r.id, mood);
        }
    }

    /// The other stream's viewers ask to change one of this side's people: it happens if this
    /// room's host lets effects from `key` in, at the same pace as effects.
    pub async fn mood_ask_in(
        &mut self,
        state: &Arc<AppState>,
        key: &str,
        person: &str,
        action: fluxtuber_redeems::MoodAction,
        ours: &Ours,
    ) {
        if !self.allowed(state, key) {
            return;
        }
        let Some(id) = ours
            .ids
            .iter()
            .find(|(_, full)| *full == person)
            .map(|(id, _)| id.clone())
        else {
            return;
        };
        if action.validate().is_err() {
            return;
        }
        self.last_played = Some(Instant::now());
        crate::redeems::moods::apply(state, &id, &action).await;
    }

    fn allowed(&self, state: &AppState, key: &str) -> bool {
        let yes = state
            .room
            .read(|r| r.linked(key).is_some_and(|l| l.approved && l.effects));
        yes && self.last_played.is_none_or(|at| at.elapsed() >= PACE)
    }

    /// A play from the link: it plays here if this room's host lets effects from `key` in.
    pub fn take(
        &mut self,
        state: &AppState,
        key: &str,
        person: &str,
        play: EffectPlay,
        ours: &Ours,
        theirs: &[Remote],
    ) {
        if !self.allowed(state, key) {
            return;
        }
        let Some(id) = ours
            .ids
            .iter()
            .find(|(_, full)| *full == person)
            .map(|(id, _)| id.clone())
            .or_else(|| {
                theirs
                    .iter()
                    .find(|r| r.person == person)
                    .map(|r| r.id.clone())
            })
        else {
            return;
        };
        if !state.redeems.effects.knows(&play.effect) {
            return;
        }
        let Some(play) = play.play() else {
            return;
        };
        self.forget_old();
        self.came.push_back((
            (
                play.effect.as_str().to_owned(),
                play.seed,
                person.to_owned(),
            ),
            Instant::now(),
        ));
        self.last_played = Some(Instant::now());
        state.redeems.play_on(&state.hub, &id, play);
    }
}
