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

#[cfg(feature = "camera")]
pub mod camera;
pub mod follow;
pub mod keys;
pub mod models;
pub mod openseeface;
pub mod pointer;
pub mod pose;
pub mod stick;

pub use follow::{Follow, follow};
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
    /// What parts with a `look` follow: the head, the eyes, the mouse pointer or W A S D and the
    /// arrow keys (X11 only), or a gamepad's left stick.
    #[serde(default)]
    pub look: LookAt,
    /// Who sees the face: OpenSeeFace beside FluxTuber, or FluxTuber itself from a camera.
    #[serde(default)]
    pub source: Source,
    /// The camera FluxTuber reads itself, such as `/dev/video0`.
    #[serde(default)]
    pub camera: Option<String>,
    /// FluxTuber's own tracking takes the slower and more exact landmark model.
    #[serde(default)]
    pub exact: bool,
}

/// Who sees the face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// OpenSeeFace, which sends what it sees over UDP.
    #[default]
    OpenSeeFace,
    /// FluxTuber itself, from a camera, with OpenSeeFace's models.
    Camera,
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
    /// A gamepad's left stick, on X11 and Wayland alike.
    Gamepad,
    /// W A S D and the arrow keys, held in any window, on an X11 desktop.
    Keys,
    /// The eyes: from the gaze model in FluxTuber's own tracking, or from the pupils
    /// OpenSeeFace sends.
    Eyes,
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
            // A fresh start takes FluxTuber's own tracking, which needs no other program; a
            // saved file from before it existed keeps OpenSeeFace.
            source: if cfg!(target_os = "linux") {
                Source::Camera
            } else {
                Source::OpenSeeFace
            },
            camera: None,
            exact: false,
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
        if let Some(camera) = &self.camera
            && !is_camera_path(camera)
        {
            return Err("a camera is /dev/video and a number".into());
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

/// `true` for a path FluxTuber opens as a camera: `/dev/video` and a number.
pub fn is_camera_path(path: &str) -> bool {
    path.strip_prefix("/dev/video")
        .is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The watch for parts that follow the mouse, a gamepad or keys, when the settings ask for one.
fn follower(state: &Arc<AppState>, look: LookAt, person: &str) -> Option<pointer::Watch> {
    match look {
        LookAt::Mouse => Some(pointer::watch(state.clone(), person.to_owned())),
        LookAt::Gamepad => Some(stick::watch(state.clone(), person.to_owned())),
        LookAt::Keys => Some(keys::watch(state.clone(), person.to_owned())),
        LookAt::Face | LookAt::Eyes => None,
    }
}

struct Running {
    task: AbortHandle,
    /// The camera being read, while FluxTuber sees the face itself.
    #[cfg(feature = "camera")]
    camera: Option<camera::Reading>,
    /// The mouse pointer's or the gamepad's watch, while parts follow either.
    pointer: Option<pointer::Watch>,
}

/// Face tracking in the server.
#[derive(Default)]
pub struct Face {
    path: Option<PathBuf>,
    /// Where the models of FluxTuber's own tracking are kept.
    models: PathBuf,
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
            models: models::folder(dir),
            settings: Mutex::new(settings),
            ..Self::default()
        })
    }

    /// The model files of FluxTuber's own tracking.
    pub fn models(&self) -> models::Files {
        models::files(&self.models)
    }

    /// Downloads the model files that are missing.
    pub async fn fetch_models(&self, exact: bool) -> Result<(), String> {
        models::fetch(&self.models, exact).await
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
        #[cfg(feature = "camera")]
        drop(old.camera);
    }
    let settings = face.settings();
    let Some(person) = settings.person.clone().filter(|_| settings.enabled) else {
        face.set_status(Status::default());
        return;
    };
    if settings.source == Source::Camera {
        watch_camera(state, &settings, person);
        return;
    }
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
            let pointer = follower(state, settings.look, &person);
            let task = tokio::spawn(listen(state.clone(), person, socket));
            *lock(&face.running) = Some(Running {
                task: task.abort_handle(),
                #[cfg(feature = "camera")]
                camera: None,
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

/// Starts FluxTuber's own tracking from the chosen camera.
#[cfg(feature = "camera")]
fn watch_camera(state: &Arc<AppState>, settings: &Settings, person: String) {
    let face = &state.face;
    let fail = |why: &str| {
        face.set_status(Status {
            listening: false,
            error: Some(why.into()),
            seen_ms_ago: None,
        });
    };
    let Some(device) = settings.camera.clone() else {
        return fail("no camera is chosen");
    };
    let files = face.models();
    if !(if settings.exact {
        files.exact_ready
    } else {
        files.ready
    }) {
        return fail("the face models are not downloaded yet");
    }
    face.set_status(Status {
        listening: true,
        ..Status::default()
    });
    let pointer = follower(state, settings.look, &person);
    let (reading, task) = camera::start(
        state.clone(),
        person,
        PathBuf::from(device),
        face.models.clone(),
        settings.exact,
    );
    *lock(&face.running) = Some(Running {
        task: task.abort_handle(),
        camera: Some(reading),
        pointer,
    });
}

#[cfg(not(feature = "camera"))]
fn watch_camera(state: &Arc<AppState>, _settings: &Settings, _person: String) {
    state.face.set_status(Status {
        listening: false,
        error: Some("this FluxTuber was built without the camera".into()),
        seen_ms_ago: None,
    });
}

async fn listen(state: Arc<AppState>, person: String, socket: tokio::net::UdpSocket) {
    let mut buf = vec![0u8; 64 * 1024];
    let mut follower = follow::Follower::default();
    loop {
        let Ok(len) = socket.recv(&mut buf).await else {
            continue;
        };
        if let Some(seen) = openseeface::first_face(&buf[..len]) {
            follower.seen(&state, &person, &seen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_start_looks_itself_and_an_old_file_keeps_openseeface() {
        if cfg!(target_os = "linux") {
            assert_eq!(Settings::default().source, Source::Camera);
        }
        let old: Settings = serde_json::from_str(r#"{"enabled": true}"#).expect("old settings");
        assert_eq!(old.source, Source::OpenSeeFace);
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
