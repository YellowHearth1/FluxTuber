//! Who is speaking right now, and the stream of changes the overlays listen to.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use fluxtuber_format::Vowel;
use fluxtuber_redeems::EffectId;

use crate::moods::{Mood, Moods};
use crate::presence::Presence;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// Events kept for a slow overlay before it has to start over from a snapshot. A busy voice
/// channel produces a few events per second, so 256 covers about a minute of a stalled browser.
const EVENT_BUFFER: usize = 256;

/// How many loudness steps there are between silent and full. Smaller changes are not sent, so
/// a steady voice does not keep the browsers busy.
pub const LEVEL_STEPS: f32 = 50.0;

/// One change pushed to every overlay.
/// Switching something off, on or the other way round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    On,
    Off,
    Flip,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Event {
    /// A participant started or stopped speaking.
    Speaking {
        /// Fluxer user ID.
        fluxer_user_id: String,
        /// `true` while the person talks.
        speaking: bool,
    },
    /// How loud a participant is, from 0 (silent) to 1, for sources that measure it, such as
    /// the microphone page. Sent in steps of [`LEVEL_STEPS`], only when the step changes.
    Level {
        /// Fluxer user ID.
        fluxer_user_id: String,
        /// Loudness from 0 to 1.
        level: f32,
    },
    /// Which vowel a talking participant makes, for sources that hear it (the microphone
    /// page). `None` when no vowel is heard, and always once the person stops talking.
    Vowel {
        /// Fluxer user ID.
        fluxer_user_id: String,
        /// The vowel, written as one letter.
        vowel: Option<Vowel>,
    },
    /// Participants or avatars changed; the overlay should fetch the state again.
    Roster,
    /// Someone signed in to the room, left it or sent an avatar: for the host's window, which
    /// reads the room again. Overlays leave it alone.
    Room,
    /// For the microphone page that speaks for this person, from a hotkey or a Stream Deck:
    /// hold to talk (`hold`), or switch its microphone off, on or over (`mute`).
    MicControl {
        /// Fluxer user ID.
        fluxer_user_id: String,
        /// `true` while the talk key is held, for push-to-talk.
        #[serde(skip_serializing_if = "Option::is_none")]
        hold: Option<bool>,
        /// Microphone off, on, or the other way round.
        #[serde(skip_serializing_if = "Option::is_none")]
        mute: Option<Switch>,
    },
    /// Play an effect on one avatar. Effects on the same avatar wait for each other.
    Effect {
        /// Number of this effect, unique while the server runs.
        id: u64,
        /// Fluxer user ID of the avatar.
        fluxer_user_id: String,
        /// What plays and how.
        #[serde(flatten)]
        play: Play,
    },
    /// Stop every effect now and drop the waiting ones.
    StopEffects,
    /// Who is in the streamer's voice channel changed.
    Presence(Presence),
    /// One avatar's expression or toggles changed.
    Mood {
        fluxer_user_id: String,
        #[serde(flatten)]
        mood: Mood,
    },
}

/// One play of an effect, decided by the server before any overlay draws it, so every OBS
/// scene that shows the same friend shows the same result (docs/effects/SPEC.md §6.1).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Play {
    /// What plays.
    pub effect: EffectId,
    /// Viewer who redeemed it; empty for test buttons.
    pub viewer: String,
    /// Random numbers of this play.
    pub seed: u32,
    /// Which thrown things hit, by the index of their layer.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hits: BTreeMap<String, Vec<bool>>,
    /// Every knob of the effect with its value for this play.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f64>,
    /// What the viewer typed with the reward, for texts with `{input}`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub input: String,
    /// What this person wears instead of the effect's own costume, when the streamer chose
    /// (SPEC §6.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costume: Option<crate::costume_choice::CostumeChoice>,
    /// How long the costume this play puts on lasts, in milliseconds. The server remembers
    /// such plays, so an overlay that reloads puts the costume back on (SPEC §6.3).
    #[serde(skip)]
    pub costume_ms: Option<u64>,
}

/// A costume being worn: the play that put it on, as the overlay needs it again, and how much
/// of it is left.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Worn {
    pub fluxer_user_id: String,
    #[serde(flatten)]
    pub play: Play,
    pub remaining_ms: u64,
}

/// Speaking state shared by the whole server.
#[derive(Debug)]
pub struct Hub {
    speaking: Mutex<BTreeSet<String>>,
    /// The last loudness step sent per person, by Fluxer user ID. Silent people are left out.
    levels: Mutex<BTreeMap<String, u8>>,
    /// The vowel each talking person makes now, by Fluxer user ID, where a source hears it.
    vowels: Mutex<BTreeMap<String, Vowel>>,
    presence: Mutex<Presence>,
    sender: broadcast::Sender<Event>,
    next_effect: AtomicU64,
    /// One costume per avatar, by Fluxer user ID, with when it comes off. Kept in memory only:
    /// a restarted server is a fresh start.
    costumes: Mutex<BTreeMap<String, (Play, Instant)>>,
    /// Expressions and toggles switched away from the avatar as drawn, by Fluxer user ID.
    moods: Mutex<Moods>,
    /// Microphone pages connected now.
    mic_pages: std::sync::atomic::AtomicUsize,
    /// People whose microphone page is switched off, shown as muted like a muted Fluxer user.
    mic_muted: Mutex<BTreeSet<String>>,
    /// Guests of the room whose own microphone is connected, with how many of their devices
    /// are: they count as in voice.
    guests_on: Mutex<BTreeMap<String, usize>>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    /// Creates an empty hub.
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(EVENT_BUFFER);
        Self {
            speaking: Mutex::new(BTreeSet::new()),
            levels: Mutex::new(BTreeMap::new()),
            vowels: Mutex::new(BTreeMap::new()),
            presence: Mutex::new(Presence::default()),
            sender,
            next_effect: AtomicU64::new(1),
            costumes: Mutex::new(BTreeMap::new()),
            moods: Mutex::new(Moods::default()),
            mic_pages: std::sync::atomic::AtomicUsize::new(0),
            mic_muted: Mutex::new(BTreeSet::new()),
            guests_on: Mutex::new(BTreeMap::new()),
        }
    }

    /// Records a speaking change and tells the overlays. Repeats of the same state are dropped,
    /// so a noisy source cannot flood the browsers.
    pub fn set_speaking(&self, fluxer_user_id: &str, speaking: bool) {
        let changed = {
            let mut set = self.speaking.lock().unwrap_or_else(|p| p.into_inner());
            if speaking {
                set.insert(fluxer_user_id.to_owned())
            } else {
                set.remove(fluxer_user_id)
            }
        };
        if changed {
            // An error only means nobody listens right now, which is fine.
            let _ = self.sender.send(Event::Speaking {
                fluxer_user_id: fluxer_user_id.to_owned(),
                speaking,
            });
        }
        if !speaking {
            self.set_vowel(fluxer_user_id, None);
        }
    }

    /// Records which vowel someone makes and tells the overlays when it changed. Nobody makes a
    /// vowel while quiet, so a vowel for a quiet person is dropped.
    pub fn set_vowel(&self, fluxer_user_id: &str, vowel: Option<Vowel>) {
        let vowel = vowel.filter(|_| self.is_speaking(fluxer_user_id));
        {
            let mut vowels = self.vowels.lock().unwrap_or_else(|p| p.into_inner());
            if vowels.get(fluxer_user_id).copied() == vowel {
                return;
            }
            match vowel {
                Some(v) => vowels.insert(fluxer_user_id.to_owned(), v),
                None => vowels.remove(fluxer_user_id),
            };
        }
        let _ = self.sender.send(Event::Vowel {
            fluxer_user_id: fluxer_user_id.to_owned(),
            vowel,
        });
    }

    /// Records how loud someone is, from 0 to 1, and tells the overlays when it moved by a step.
    pub fn set_level(&self, fluxer_user_id: &str, level: f32) {
        let step = (level.clamp(0.0, 1.0) * LEVEL_STEPS).round() as u8;
        {
            let mut levels = self.levels.lock().unwrap_or_else(|p| p.into_inner());
            let before = levels.get(fluxer_user_id).copied().unwrap_or(0);
            if step == before {
                return;
            }
            if step == 0 {
                levels.remove(fluxer_user_id);
            } else {
                levels.insert(fluxer_user_id.to_owned(), step);
            }
        }
        let _ = self.sender.send(Event::Level {
            fluxer_user_id: fluxer_user_id.to_owned(),
            level: f32::from(step) / LEVEL_STEPS,
        });
    }

    /// Records who is in voice and tells the overlays when that changed.
    pub fn set_presence(&self, presence: Presence) {
        {
            let mut current = self.presence.lock().unwrap_or_else(|p| p.into_inner());
            if *current == presence {
                return;
            }
            *current = presence;
        }
        let _ = self.sender.send(Event::Presence(self.presence()));
    }

    /// Who is in voice now, with people whose microphone page is switched off counted as muted.
    pub fn presence(&self) -> Presence {
        let mut presence = self
            .presence
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let off = self.mic_muted.lock().unwrap_or_else(|p| p.into_inner());
        presence.muted.extend(off.iter().cloned());
        let guests = self.guests_on.lock().unwrap_or_else(|p| p.into_inner());
        presence.in_voice.extend(guests.keys().cloned());
        presence
    }

    /// A guest's microphone connected (`true`) or went away; they count as in voice while one
    /// of their devices is connected.
    pub fn set_guest_connected(&self, fluxer_user_id: &str, on: bool) {
        let changed = {
            let mut guests = self.guests_on.lock().unwrap_or_else(|p| p.into_inner());
            let count = guests.entry(fluxer_user_id.to_owned()).or_insert(0);
            let before = *count > 0;
            if on {
                *count += 1;
            } else {
                *count = count.saturating_sub(1);
            }
            let after = *count > 0;
            if !after {
                guests.remove(fluxer_user_id);
            }
            before != after
        };
        if changed {
            let _ = self.sender.send(Event::Presence(self.presence()));
        }
    }

    /// Records that someone's microphone page is switched off (`true`) or on again, and tells
    /// the overlays when that changed.
    pub fn set_mic_muted(&self, fluxer_user_id: &str, muted: bool) {
        let changed = {
            let mut off = self.mic_muted.lock().unwrap_or_else(|p| p.into_inner());
            if muted {
                off.insert(fluxer_user_id.to_owned())
            } else {
                off.remove(fluxer_user_id)
            }
        };
        if changed {
            let _ = self.sender.send(Event::Presence(self.presence()));
        }
    }

    /// Passes a hold-to-talk or microphone switch to the microphone pages.
    pub fn mic_control(&self, fluxer_user_id: &str, hold: Option<bool>, mute: Option<Switch>) {
        let _ = self.sender.send(Event::MicControl {
            fluxer_user_id: fluxer_user_id.to_owned(),
            hold,
            mute,
        });
    }

    /// Tells the host's window that the room changed.
    pub fn room_changed(&self) {
        let _ = self.sender.send(Event::Room);
    }

    /// Tells the overlays to reload participants and avatars.
    pub fn roster_changed(&self) {
        let _ = self.sender.send(Event::Roster);
    }

    /// Plays an effect on one avatar.
    pub fn play_effect(&self, fluxer_user_id: &str, play: Play) {
        if let Some(ms) = play.costume_ms {
            let mut worn = self.costumes.lock().unwrap_or_else(|p| p.into_inner());
            worn.insert(
                fluxer_user_id.to_owned(),
                (play.clone(), Instant::now() + Duration::from_millis(ms)),
            );
        }
        let _ = self.sender.send(Event::Effect {
            id: self.next_effect.fetch_add(1, Ordering::Relaxed),
            fluxer_user_id: fluxer_user_id.to_owned(),
            play,
        });
    }

    /// Stops every effect on every overlay.
    pub fn stop_effects(&self) {
        self.costumes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
        let _ = self.sender.send(Event::StopEffects);
    }

    /// Costumes being worn now, with what is left of them; ones that came off are forgotten.
    pub fn costumes_now(&self) -> Vec<Worn> {
        let now = Instant::now();
        let mut worn = self.costumes.lock().unwrap_or_else(|p| p.into_inner());
        worn.retain(|_, (_, until)| *until > now);
        worn.iter()
            .map(|(id, (play, until))| Worn {
                fluxer_user_id: id.clone(),
                play: play.clone(),
                remaining_ms: u64::try_from(until.duration_since(now).as_millis())
                    .unwrap_or(u64::MAX),
            })
            .collect()
    }

    /// What one avatar shows now.
    pub fn mood(&self, fluxer_user_id: &str) -> Mood {
        self.moods
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(fluxer_user_id)
    }

    /// Changes what one avatar shows and tells the overlays, unless nothing changed.
    pub fn set_mood(&self, fluxer_user_id: &str, mood: Mood) {
        let changed = self
            .moods
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .set(fluxer_user_id, mood.clone());
        if changed {
            let _ = self.sender.send(Event::Mood {
                fluxer_user_id: fluxer_user_id.to_owned(),
                mood,
            });
        }
    }

    /// Every avatar not shown as drawn.
    pub fn moods_now(&self) -> BTreeMap<String, Mood> {
        self.moods
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .all()
            .clone()
    }

    /// A microphone page connected (`true`) or went away.
    pub fn mic_page(&self, open: bool) {
        if open {
            self.mic_pages.fetch_add(1, Ordering::Relaxed);
        } else {
            self.mic_pages.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// How many microphone pages are connected now.
    pub fn mic_pages(&self) -> usize {
        self.mic_pages.load(Ordering::Relaxed)
    }

    /// Whether this person speaks right now.
    pub fn is_speaking(&self, fluxer_user_id: &str) -> bool {
        let set = self.speaking.lock().unwrap_or_else(|p| p.into_inner());
        set.contains(fluxer_user_id)
    }

    /// Everyone who speaks right now.
    pub fn speaking_now(&self) -> Vec<String> {
        let set = self.speaking.lock().unwrap_or_else(|p| p.into_inner());
        set.iter().cloned().collect()
    }

    /// A new listener for changes.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.sender.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_are_not_broadcast() {
        let hub = Hub::new();
        let mut rx = hub.subscribe();
        hub.set_speaking("42", true);
        hub.set_speaking("42", true);
        hub.set_speaking("42", false);
        assert_eq!(
            rx.try_recv().ok(),
            Some(Event::Speaking {
                fluxer_user_id: "42".into(),
                speaking: true
            })
        );
        assert_eq!(
            rx.try_recv().ok(),
            Some(Event::Speaking {
                fluxer_user_id: "42".into(),
                speaking: false
            })
        );
        assert!(rx.try_recv().is_err());
        assert!(hub.speaking_now().is_empty());
    }

    #[test]
    fn vowels_come_only_while_talking_and_go_when_talking_stops() {
        let hub = Hub::new();
        hub.set_vowel("42", Some(Vowel::A));
        let mut rx = hub.subscribe();
        assert!(rx.try_recv().is_err(), "a quiet person makes no vowel");
        hub.set_speaking("42", true);
        hub.set_vowel("42", Some(Vowel::O));
        hub.set_vowel("42", Some(Vowel::O));
        hub.set_speaking("42", false);
        let vowels: Vec<Event> = std::iter::from_fn(|| rx.try_recv().ok())
            .filter(|e| matches!(e, Event::Vowel { .. }))
            .collect();
        let vowel = |v| Event::Vowel {
            fluxer_user_id: "42".into(),
            vowel: v,
        };
        assert_eq!(vowels, [vowel(Some(Vowel::O)), vowel(None)]);
        let json = serde_json::to_string(&vowel(Some(Vowel::E))).expect("json");
        assert_eq!(json, r#"{"t":"vowel","fluxer_user_id":"42","vowel":"e"}"#);
    }

    #[test]
    fn a_switched_off_microphone_page_counts_as_muted() {
        let hub = Hub::new();
        let mut rx = hub.subscribe();
        hub.set_mic_muted("42", true);
        hub.set_mic_muted("42", true);
        let Ok(Event::Presence(p)) = rx.try_recv() else {
            panic!("a presence event");
        };
        assert!(p.muted.contains("42") && !p.active);
        assert!(rx.try_recv().is_err(), "the same state is sent once");
        // Fluxer's own view does not wipe it out.
        hub.set_presence(Presence {
            active: true,
            ..Presence::default()
        });
        assert!(hub.presence().muted.contains("42"));
        hub.set_mic_muted("42", false);
        assert!(!hub.presence().muted.contains("42"));
    }

    #[test]
    fn levels_are_sent_in_steps_and_silence_once() {
        let hub = Hub::new();
        let mut rx = hub.subscribe();
        hub.set_level("42", 0.5);
        hub.set_level("42", 0.505);
        hub.set_level("42", 0.0);
        hub.set_level("42", -1.0);
        assert_eq!(
            rx.try_recv().ok(),
            Some(Event::Level {
                fluxer_user_id: "42".into(),
                level: 0.5
            })
        );
        assert_eq!(
            rx.try_recv().ok(),
            Some(Event::Level {
                fluxer_user_id: "42".into(),
                level: 0.0
            })
        );
        assert!(rx.try_recv().is_err(), "the same step is not sent twice");
        let json = serde_json::to_value(Event::Level {
            fluxer_user_id: "42".into(),
            level: 0.5,
        })
        .expect("json");
        assert_eq!(json["t"], "level");
    }

    fn play(costume_ms: Option<u64>) -> Play {
        Play {
            effect: EffectId::new("frog"),
            viewer: String::new(),
            seed: 1,
            hits: BTreeMap::new(),
            params: BTreeMap::new(),
            input: String::new(),
            costume: None,
            costume_ms,
        }
    }

    #[test]
    fn costumes_are_remembered_until_they_end_or_stop() {
        let hub = Hub::new();
        hub.play_effect("1", play(Some(60_000)));
        hub.play_effect("2", play(None));
        hub.play_effect("3", play(Some(0)));
        let worn = hub.costumes_now();
        assert_eq!(worn.len(), 1, "no costume and a finished one are not kept");
        assert_eq!(worn[0].fluxer_user_id, "1");
        assert!(worn[0].remaining_ms > 59_000 && worn[0].remaining_ms <= 60_000);
        let json = serde_json::to_value(&worn[0]).expect("json");
        assert_eq!(json["effect"], "frog");
        assert!(json.get("costume_ms").is_none());
        hub.stop_effects();
        assert!(hub.costumes_now().is_empty());
    }

    #[test]
    fn same_presence_is_sent_once() {
        let hub = Hub::new();
        let mut rx = hub.subscribe();
        hub.set_presence(Presence::default());
        assert!(rx.try_recv().is_err(), "nothing changed");
        let presence = Presence {
            active: true,
            ..Presence::default()
        };
        hub.set_presence(presence.clone());
        hub.set_presence(presence.clone());
        assert_eq!(rx.try_recv().ok(), Some(Event::Presence(presence)));
        assert!(rx.try_recv().is_err());
        let json = serde_json::to_value(Event::Presence(hub.presence())).expect("json");
        assert_eq!(json["t"], "presence");
        assert_eq!(json["active"], true);
    }
}
