//! The streamer's microphone inside the program (PLAN-PNGTUBER.md stage A): the server listens
//! itself, so the avatar talks with no browser page open. It speaks for one person on the list,
//! like the microphone page, and counts as one: hotkeys and push-to-talk reach it, and its own
//! microphone wins over Fluxer voice while it listens. Settings are kept in `local-mic.json`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc};
use tokio::task::AbortHandle;

use crate::http::AppState;
use crate::hub::{Event, Switch};
use crate::library::LibraryError;
use crate::store::{read_json, write_json};

pub mod gate;
pub mod quiet;

#[cfg(feature = "local-mic")]
mod capture;
mod choices;
mod mine;
pub mod vowel;
pub use mine::VowelView;

#[cfg(not(feature = "local-mic"))]
mod capture {
    //! Built without the microphone: nothing to list, nothing to open.
    #[derive(Debug, Clone, serde::Serialize)]
    pub struct Device {
        pub id: String,
        pub name: String,
    }
    pub struct Listening;
    pub fn devices() -> Vec<Device> {
        Vec::new()
    }
    pub fn start(
        _: Option<&str>,
        _: tokio::sync::mpsc::Sender<super::Window>,
    ) -> Result<(Listening, String), String> {
        Err("this FluxTuber was built without the microphone".into())
    }
}

pub use capture::Device;

/// About 20 ms of sound from the microphone.
#[derive(Debug, Clone)]
pub struct Window {
    /// Loudness over all channels, as the root mean square.
    pub rms: f32,
    /// The first channel's samples, for the vowel ear.
    pub mono: Vec<f32>,
    /// Samples a second.
    pub rate: u32,
}

/// Whether this build can listen to a microphone at all.
pub const AVAILABLE: bool = cfg!(feature = "local-mic");

/// The shortest gap between two loudness updates sent to the overlays, as for the page.
const LEVEL_GAP: Duration = Duration::from_millis(40);

/// What the streamer chose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Listening is switched on.
    #[serde(default)]
    pub enabled: bool,
    /// Whom it speaks for, by Fluxer ID.
    #[serde(default)]
    pub person: Option<String>,
    /// Which microphone; none for the system's default.
    #[serde(default)]
    pub device: Option<String>,
    /// From which loudness (0 to 1, as on the microphone page) the person talks.
    #[serde(default = "threshold")]
    pub threshold: f64,
    /// How long talking lasts after the voice drops, in milliseconds.
    #[serde(default = "hold_ms")]
    pub hold_ms: u32,
    /// Talks only while the talk key is held (`POST /api/people/{id}/mic`).
    #[serde(default)]
    pub push_to_talk: bool,
    /// The streamer's own F1 and F2 for the vowels they stored.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vowels: vowel::Mine,
}

fn threshold() -> f64 {
    0.35
}

fn hold_ms() -> u32 {
    300
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            person: None,
            device: None,
            threshold: threshold(),
            hold_ms: hold_ms(),
            push_to_talk: false,
            vowels: vowel::Mine::new(),
        }
    }
}

impl Settings {
    /// Checks the limits; a short English reason when something is wrong.
    pub fn check(&self) -> Result<(), String> {
        if !self.threshold.is_finite() || !(0.0..=1.0).contains(&self.threshold) {
            return Err("threshold is 0 to 1".into());
        }
        if !(50..=3000).contains(&self.hold_ms) {
            return Err("hold is 50 to 3000 ms".into());
        }
        if self.enabled && self.person.is_none() {
            return Err("pick whom the microphone speaks for".into());
        }
        if self.vowels.values().any(|f| !vowel::plausible(*f)) {
            return Err("a stored vowel is out of range".into());
        }
        if self
            .device
            .as_ref()
            .is_some_and(|d| d.is_empty() || d.len() > 512)
        {
            return Err("unknown microphone".into());
        }
        Ok(())
    }
}

/// Where listening stands, for the settings window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// The microphone is open.
    pub listening: bool,
    /// The open microphone's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    /// Why it could not open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Whether the streamer talks into the microphone in the program, and the loudness step
/// above the threshold, 0 to 15; what a friend's room is sent (member_link.rs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Talk {
    pub on: bool,
    pub lv: u8,
}

struct Running {
    task: AbortHandle,
}

/// The microphone in the program.
#[derive(Default)]
pub struct LocalMic {
    path: Option<PathBuf>,
    settings: Mutex<Settings>,
    status: Mutex<Status>,
    running: Mutex<Option<Running>>,
    /// The latest loudness, 0 to 1, as `f32` bits.
    level: Arc<AtomicU32>,
    talk: tokio::sync::watch::Sender<Talk>,
    /// A vowel being stored now.
    storing: Mutex<Option<mine::Storing>>,
    /// How the last vowel storing ended.
    last_stored: Mutex<Option<mine::Stored>>,
    /// The quiet being measured now.
    quiet: Mutex<Option<quiet::Measuring>>,
    /// How the last measuring of the quiet ended.
    last_quiet: Mutex<Option<quiet::Measured>>,
}

impl LocalMic {
    /// Reads the saved settings from the data folder.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let path = dir.join("local-mic.json");
        let settings: Settings = read_json(&path)?;
        Ok(Self {
            path: Some(path),
            settings: Mutex::new(settings),
            ..Self::default()
        })
    }

    /// Follows the streamer's talking.
    pub fn talk(&self) -> tokio::sync::watch::Receiver<Talk> {
        self.talk.subscribe()
    }

    fn set_talk(&self, talk: Talk) {
        self.talk.send_if_modified(|now| {
            let changed = *now != talk;
            *now = talk;
            changed
        });
    }

    /// The streamer's choices.
    pub fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Where listening stands.
    pub fn status(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// The latest loudness, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// The microphones the system offers, without ALSA's plugins and repeats (see
    /// [`choices::tidy`]); the saved one always among them.
    pub fn devices(&self) -> Vec<Device> {
        let listed = capture::devices()
            .into_iter()
            .map(|d| choices::Listed {
                id: d.id,
                name: d.name,
            })
            .collect();
        choices::tidy(listed, self.settings().device.as_deref())
            .into_iter()
            .map(|d| Device {
                id: d.id,
                name: d.name,
            })
            .collect()
    }

    /// Saves new choices. Call [`apply`] after it to listen with them.
    pub fn set(&self, settings: Settings) -> Result<(), LibraryError> {
        settings.check().map_err(LibraryError::Invalid)?;
        if let Some(path) = &self.path {
            write_json(path, &settings, false)?;
        }
        *self.settings.lock().unwrap_or_else(|p| p.into_inner()) = settings;
        Ok(())
    }

    fn set_status(&self, status: Status) {
        *self.status.lock().unwrap_or_else(|p| p.into_inner()) = status;
    }
}

impl std::fmt::Debug for LocalMic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalMic")
            .field("settings", &self.settings())
            .field("status", &self.status())
            .finish_non_exhaustive()
    }
}

/// Stops listening, then listens again as the settings say. Call once at start and after each
/// change; needs a Tokio runtime.
pub fn apply(state: &Arc<AppState>) {
    let mic = &state.local_mic;
    if let Some(old) = mic.running.lock().unwrap_or_else(|p| p.into_inner()).take() {
        old.task.abort();
    }
    let settings = mic.settings();
    let Some(person) = settings.person.clone().filter(|_| settings.enabled) else {
        mic.set_status(Status::default());
        mic.level.store(0, Ordering::Relaxed);
        return;
    };
    let (tx, rx) = mpsc::channel(64);
    match capture::start(settings.device.as_deref(), tx) {
        Ok((listening, name)) => {
            mic.set_status(Status {
                listening: true,
                device_name: Some(name),
                error: None,
            });
            let task = tokio::spawn(listen(state.clone(), settings, person, rx, listening));
            *mic.running.lock().unwrap_or_else(|p| p.into_inner()) = Some(Running {
                task: task.abort_handle(),
            });
        }
        Err(error) => {
            tracing::warn!("microphone: {error}");
            mic.set_status(Status {
                listening: false,
                device_name: None,
                error: Some(error),
            });
        }
    }
}

/// Tells the hub that the person's own microphone came or went, and undoes it when dropped,
/// also when the task is aborted.
struct Speaking {
    state: Arc<AppState>,
    person: String,
}

impl Speaking {
    fn new(state: Arc<AppState>, person: String) -> Self {
        state.hub.mic_page(true);
        state.hub.own_mic(&person, true);
        Self { state, person }
    }
}

impl Drop for Speaking {
    fn drop(&mut self) {
        let hub = &self.state.hub;
        hub.own_says(&self.person, false);
        hub.set_mic_muted(&self.person, false);
        hub.own_mic(&self.person, false);
        hub.mic_page(false);
        self.state.local_mic.level.store(0, Ordering::Relaxed);
        self.state.local_mic.set_talk(Talk::default());
    }
}

async fn listen(
    state: Arc<AppState>,
    settings: Settings,
    person: String,
    mut levels: mpsc::Receiver<Window>,
    listening: capture::Listening,
) {
    let _listening = listening;
    let speaking = Speaking::new(state.clone(), person.clone());
    let hub = &speaking.state.hub;
    let mut events = hub.subscribe();
    let mut threshold = settings.threshold as f32;
    let mut gate = gate::Gate::new(
        threshold,
        u64::from(settings.hold_ms),
        settings.push_to_talk,
    );
    let started = Instant::now();
    let mut last_level: Option<Instant> = None;
    let mut ear = vowel::Ear::default();
    loop {
        tokio::select! {
            window = levels.recv() => {
                let Some(window) = window else { break };
                let value = gate::level(window.rms);
                state.local_mic.level.store(value.to_bits(), Ordering::Relaxed);
                if let Some(measured) = state.local_mic.hear_quiet(value, Instant::now()) {
                    threshold = measured as f32;
                    gate.threshold = threshold;
                }
                let now_ms = started.elapsed().as_millis() as u64;
                if let Some(on) = gate.feed(value, now_ms) {
                    hub.own_says(&person, on);
                    last_level = None;
                }
                let due = last_level.is_none_or(|t| t.elapsed() >= LEVEL_GAP);
                if gate.talking() && due {
                    hub.own_level(&person, gate::above(value, threshold));
                    last_level = Some(Instant::now());
                }
                state.local_mic.set_talk(Talk {
                    on: gate.talking(),
                    lv: gate::step(gate::above(value, threshold)),
                });
                if gate.talking() {
                    let formants = (window.rms >= vowel::VOICE_RMS)
                        .then(|| vowel::formants(&window.mono, f64::from(window.rate)))
                        .flatten();
                    state.local_mic.hear_for_store(formants);
                    // Read each time: a vowel stored or forgotten counts from the next frame.
                    let mine = state.local_mic.mine();
                    let heard = formants.and_then(|f| vowel::nearest_with(f, &mine));
                    if let Some(change) = ear.hear(heard) {
                        hub.own_vowel(&person, change);
                    }
                } else if ear.quiet() {
                    hub.own_vowel(&person, None);
                }
            }
            event = events.recv() => match event {
                Ok(Event::MicControl { fluxer_user_id, hold, mute }) if fluxer_user_id == person => {
                    if let Some(held) = hold {
                        gate.held = held;
                    }
                    if let Some(mute) = mute {
                        gate.muted = match mute {
                            Switch::On => true,
                            Switch::Off => false,
                            Switch::Flip => !gate.muted,
                        };
                        hub.set_mic_muted(&person, gate.muted);
                    }
                    // A change of keys takes effect at once, not with the next sound.
                    let now_ms = started.elapsed().as_millis() as u64;
                    if let Some(on) = gate.feed(state.local_mic.level(), now_ms) {
                        hub.own_says(&person, on);
                        state.local_mic.set_talk(Talk { on, lv: 0 });
                    }
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => break,
            },
        }
    }
    state.local_mic.set_status(Status {
        listening: false,
        device_name: None,
        error: Some("the microphone stopped".into()),
    });
}
