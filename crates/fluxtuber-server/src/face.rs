//! Face tracking (PLAN-PNGTUBER.md stage H): a face tracker watches the camera and the avatar
//! of one person on the list closes its eyes, opens its mouth and leans with the head. The
//! first tracker FluxTuber hears is OpenSeeFace, which sends what it sees over UDP; it reads
//! any camera, including the virtual camera of OBS, so a camera already set up in OBS works.
//! FluxTuber listens on 127.0.0.1 only. Settings are kept in `face.json`.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::http::AppState;
use crate::library::LibraryError;
use crate::store::{read_json, write_json};

pub mod openseeface;
pub mod pointer;
pub mod pose;

pub use pose::Pose;

/// The port OpenSeeFace sends to unless told otherwise.
pub const OPENSEEFACE_PORT: u16 = 11573;

/// The shortest gap between two face updates sent to the overlays: about 30 a second.
const GAP: Duration = Duration::from_millis(33);

/// How much of the way to the newest angles one update goes.
const SMOOTH: f32 = 0.5;

/// An eye counts as shut below this, as OpenSeeFace itself shows it.
const EYE_SHUT: f32 = 0.3;

/// The mouth counts as open above this.
const MOUTH_OPEN: f32 = 0.25;

/// What the streamer chose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Listening for the tracker is switched on.
    #[serde(default)]
    pub enabled: bool,
    /// Whose avatar follows the face, by Fluxer ID.
    #[serde(default)]
    pub person: Option<String>,
    /// The UDP port the tracker sends to.
    #[serde(default = "port")]
    pub port: u16,
    /// How far the avatar leans and tilts with the head, 0 (not at all) to 2.
    #[serde(default = "one")]
    pub strength: f32,
    /// Moves as a mirror image does, as the streamer sees themselves in a mirror.
    #[serde(default = "yes")]
    pub mirror: bool,
    /// The avatar's eyes close with the streamer's.
    #[serde(default = "yes")]
    pub eyes: bool,
    /// The avatar's mouth opens with the streamer's, also without a sound.
    #[serde(default)]
    pub mouth: bool,
    /// How the streamer sits when they sit straight.
    #[serde(default)]
    pub straight: Pose,
    /// What parts with a `look` follow: the head, or the mouse pointer (X11 only).
    #[serde(default)]
    pub look: LookAt,
}

/// What parts with a `look` follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookAt {
    /// The head, as the face tracker sees it.
    #[default]
    Face,
    /// The mouse pointer on an X11 desktop.
    Mouse,
}

fn port() -> u16 {
    OPENSEEFACE_PORT
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            person: None,
            port: port(),
            strength: one(),
            mirror: true,
            eyes: true,
            mouth: false,
            straight: Pose::default(),
            look: LookAt::Face,
        }
    }
}

impl Settings {
    /// Checks the limits; a short English reason when something is wrong.
    pub fn check(&self) -> Result<(), String> {
        if self.port < 1024 {
            return Err("the port is 1024 to 65535".into());
        }
        if !self.strength.is_finite() || !(0.0..=2.0).contains(&self.strength) {
            return Err("strength is 0 to 2".into());
        }
        let p = self.straight;
        if ![p.pitch, p.yaw, p.roll]
            .iter()
            .all(|a| a.is_finite() && a.abs() <= 180.0)
        {
            return Err("the straight pose is -180 to 180 degrees".into());
        }
        Ok(())
    }
}

/// Where listening stands, for the settings window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// The port is open.
    pub listening: bool,
    /// Why it is not, in English from the system.
    pub error: Option<String>,
    /// How long ago the last face came, in milliseconds; `None` before the first.
    pub seen_ms_ago: Option<u64>,
}

struct Running {
    task: AbortHandle,
    /// The mouse pointer's watch, while parts follow the mouse.
    pointer: Option<pointer::Watch>,
}

/// Face tracking in the server.
#[derive(Default)]
pub struct Face {
    path: Option<PathBuf>,
    settings: Mutex<Settings>,
    status: Mutex<Status>,
    /// When the last face came and how it was turned, before counting from straight.
    last: Mutex<Option<(Instant, Pose)>>,
    running: Mutex<Option<Running>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Face {
    /// Reads the saved settings from the data folder.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let path = dir.join("face.json");
        let settings: Settings = read_json(&path)?;
        Ok(Self {
            path: Some(path),
            settings: Mutex::new(settings),
            ..Self::default()
        })
    }

    /// The streamer's choices.
    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Where listening stands now.
    pub fn status(&self) -> Status {
        let mut status = lock(&self.status).clone();
        status.seen_ms_ago = lock(&self.last)
            .map(|(at, _)| u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX));
        status
    }

    /// Saves new choices. Call [`apply`] after it to listen with them.
    pub fn set(&self, settings: Settings) -> Result<(), LibraryError> {
        settings.check().map_err(LibraryError::Invalid)?;
        if let Some(path) = &self.path {
            write_json(path, &settings, false)?;
        }
        *lock(&self.settings) = settings;
        Ok(())
    }

    /// Takes the head as it is now as sitting straight. `false` when no face came in the last
    /// two seconds.
    pub fn straighten(&self) -> Result<bool, LibraryError> {
        let Some((at, pose)) = *lock(&self.last) else {
            return Ok(false);
        };
        if at.elapsed() > Duration::from_secs(2) {
            return Ok(false);
        }
        let settings = Settings {
            straight: pose,
            ..self.settings()
        };
        self.set(settings)?;
        Ok(true)
    }

    fn set_status(&self, status: Status) {
        *lock(&self.status) = status;
    }
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Face")
            .field("settings", &self.settings())
            .finish_non_exhaustive()
    }
}

/// Stops listening, then listens again as the settings say. Call once at start and after each
/// change; needs a Tokio runtime.
pub async fn apply(state: &Arc<AppState>) {
    let face = &state.face;
    if let Some(old) = lock(&face.running).take() {
        old.task.abort();
        drop(old.pointer);
    }
    let settings = face.settings();
    let Some(person) = settings.person.clone().filter(|_| settings.enabled) else {
        face.set_status(Status::default());
        return;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, settings.port));
    // A stopped listener lets its port go a moment after it is told to.
    let mut bound = tokio::net::UdpSocket::bind(addr).await;
    for _ in 0..20 {
        if bound.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        bound = tokio::net::UdpSocket::bind(addr).await;
    }
    match bound {
        Ok(socket) => {
            face.set_status(Status {
                listening: true,
                ..Status::default()
            });
            let pointer = (settings.look == LookAt::Mouse)
                .then(|| pointer::watch(state.clone(), person.clone()));
            let task = tokio::spawn(listen(state.clone(), person, socket));
            *lock(&face.running) = Some(Running {
                task: task.abort_handle(),
                pointer,
            });
        }
        Err(e) => {
            tracing::warn!("face tracking: cannot listen on {addr}: {e}");
            face.set_status(Status {
                listening: false,
                error: Some(e.to_string()),
                seen_ms_ago: None,
            });
        }
    }
}

/// What the overlays are told about one face.
#[derive(Debug, Clone, PartialEq)]
pub struct Follow {
    /// Both eyes shut; `None` when the eyes do not follow.
    pub eyes_shut: Option<bool>,
    /// The mouth is open; `None` when the mouth does not follow.
    pub mouth_open: Option<bool>,
    /// Lean sideways and up or down, -1 to 1, and tilt in degrees.
    pub x: f32,
    pub y: f32,
    pub tilt: f32,
}

/// What the avatar does for one face seen, with the angles already smoothed.
pub fn follow(settings: &Settings, seen: &openseeface::Seen, pose: Pose) -> Follow {
    let (x, y, tilt) = if seen.fitted {
        pose::lean(
            pose.from(settings.straight),
            settings.strength,
            settings.mirror,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    Follow {
        eyes_shut: settings
            .eyes
            .then(|| seen.eyes.iter().all(|e| *e < EYE_SHUT)),
        mouth_open: settings.mouth.then_some(seen.mouth > MOUTH_OPEN),
        x,
        y,
        tilt,
    }
}

async fn listen(state: Arc<AppState>, person: String, socket: tokio::net::UdpSocket) {
    let mut buf = vec![0u8; 64 * 1024];
    let mut smooth: Option<Pose> = None;
    let mut sent: Option<(Instant, Follow)> = None;
    loop {
        let Ok(len) = socket.recv(&mut buf).await else {
            continue;
        };
        let Some(seen) = openseeface::first_face(&buf[..len]) else {
            continue;
        };
        let raw = Pose::of_tracker(seen.euler);
        let now = Instant::now();
        *lock(&state.face.last) = Some((now, raw));
        let pose = match smooth {
            Some(old) if seen.fitted => old.towards(raw, SMOOTH),
            _ => raw,
        };
        smooth = Some(pose);
        // Read each time, so «Сиджу прямо» counts at once without listening anew.
        let next = follow(&state.face.settings(), &seen, pose);
        // The eyes and the mouth go at once; leaning waits for its turn.
        let due = match &sent {
            None => true,
            Some((at, last)) => {
                last.eyes_shut != next.eyes_shut
                    || last.mouth_open != next.mouth_open
                    || (now.duration_since(*at) >= GAP && *last != next)
            }
        };
        if due {
            state.hub.face(&person, &next);
            sent = Some((now, next));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openseeface::Seen;

    #[test]
    fn eyes_and_mouth_follow_only_when_chosen() {
        let seen = Seen {
            eyes: [0.1, 0.2],
            euler: [180.0, 0.0, 90.0],
            mouth: 0.6,
            fitted: true,
        };
        let pose = Pose::of_tracker(seen.euler);
        let plain = follow(&Settings::default(), &seen, pose);
        assert_eq!(plain.eyes_shut, Some(true));
        assert_eq!(
            plain.mouth_open, None,
            "the mouth follows the voice unless chosen"
        );
        let quiet = Settings {
            eyes: false,
            mouth: true,
            ..Settings::default()
        };
        let both = follow(&quiet, &seen, pose);
        assert_eq!((both.eyes_shut, both.mouth_open), (None, Some(true)));
        let one_open = Seen {
            eyes: [0.1, 0.9],
            ..seen
        };
        assert_eq!(
            follow(&Settings::default(), &one_open, pose).eyes_shut,
            Some(false),
            "a wink is not a blink"
        );
    }

    #[test]
    fn a_face_without_its_3d_fit_does_not_lean() {
        let seen = Seen {
            eyes: [1.0, 1.0],
            euler: [150.0, 40.0, 120.0],
            mouth: 0.0,
            fitted: false,
        };
        let f = follow(&Settings::default(), &seen, Pose::of_tracker(seen.euler));
        assert_eq!((f.x, f.y, f.tilt), (0.0, 0.0, 0.0));
    }

    #[test]
    fn settings_have_limits() {
        assert!(Settings::default().check().is_ok());
        assert!(
            Settings {
                port: 80,
                ..Settings::default()
            }
            .check()
            .is_err()
        );
        assert!(
            Settings {
                strength: 3.0,
                ..Settings::default()
            }
            .check()
            .is_err()
        );
        assert!(
            Settings {
                strength: f32::NAN,
                ..Settings::default()
            }
            .check()
            .is_err()
        );
    }
}
