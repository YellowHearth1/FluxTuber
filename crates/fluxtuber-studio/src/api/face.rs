//! Face tracking on the server (`/api/face`, server face.rs): OpenSeeFace beside FluxTuber, or
//! FluxTuber itself from a camera, watches the face, and one person's avatar follows it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ApiError, Client};

/// The port OpenSeeFace sends to unless told otherwise.
pub const OPENSEEFACE_PORT: u16 = 11573;

/// What the streamer chose, as the server keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub person: Option<String>,
    #[serde(default = "port")]
    pub port: u16,
    /// How far the avatar leans with the head, 0 to 2.
    #[serde(default = "one")]
    pub strength: f32,
    #[serde(default = "yes")]
    pub mirror: bool,
    #[serde(default = "yes")]
    pub eyes: bool,
    #[serde(default)]
    pub mouth: bool,
    /// How the streamer sits straight; only «Сиджу прямо» changes it, so it goes back as it came.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub straight: Value,
    /// What parts with a «погляд» follow.
    #[serde(default)]
    pub look: LookAt,
    /// Who sees the face.
    #[serde(default)]
    pub source: Source,
    /// The camera FluxTuber reads itself, such as `/dev/video0`.
    #[serde(default)]
    pub camera: Option<String>,
    /// FluxTuber's own tracking takes the slower and more exact model.
    #[serde(default)]
    pub exact: bool,
}

/// Who sees the face.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// OpenSeeFace, running beside FluxTuber.
    #[default]
    OpenSeeFace,
    /// FluxTuber itself, from a camera.
    Camera,
}

/// A camera the server's computer has.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CameraInfo {
    pub path: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Cameras {
    #[serde(default)]
    cameras: Vec<CameraInfo>,
}

/// The model files of FluxTuber's own tracking.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct FaceModels {
    /// The quick model is ready, so the camera can be used.
    #[serde(default)]
    pub ready: bool,
    /// The exact model is ready too.
    #[serde(default)]
    pub exact_ready: bool,
    /// The gaze model is ready, so parts can follow the eyes.
    #[serde(default)]
    pub gaze_ready: bool,
    /// Where the files are kept on the server's computer.
    #[serde(default)]
    pub folder: String,
}

/// What parts with a «погляд» follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookAt {
    /// The head, as the camera sees it.
    #[default]
    Face,
    /// The mouse pointer (X11 only).
    Mouse,
    /// A gamepad's left stick.
    Gamepad,
    /// W A S D and the arrow keys (X11 only).
    Keys,
    /// The eyes, as FluxTuber's own tracking sees them.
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

impl Default for FaceSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            person: None,
            port: port(),
            strength: one(),
            mirror: true,
            eyes: true,
            mouth: false,
            straight: Value::Null,
            look: LookAt::Face,
            // As the server starts: its own tracking where it can read a camera.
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

/// Where listening stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct FaceStatus {
    #[serde(default)]
    pub listening: bool,
    #[serde(default)]
    pub error: Option<String>,
    /// How long ago the last face came; `None` before the first.
    #[serde(default)]
    pub seen_ms_ago: Option<u64>,
}

/// The server's answer.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct FaceView {
    #[serde(default)]
    pub settings: FaceSettings,
    #[serde(default)]
    pub status: FaceStatus,
    #[serde(default)]
    pub models: FaceModels,
    /// This server can read a camera itself.
    #[serde(default)]
    pub camera_built_in: bool,
}

impl Client {
    /// Reads face tracking.
    pub async fn face(self) -> Result<FaceView, ApiError> {
        self.get::<FaceView>("/api/face").await
    }

    /// Saves its settings; the server listens again with them.
    pub async fn set_face(self, settings: FaceSettings) -> Result<FaceView, ApiError> {
        let body = serde_json::to_value(&settings).unwrap_or(Value::Null);
        self.put::<FaceView>("/api/face", body).await
    }

    /// The cameras of the server's computer.
    pub async fn face_cameras(self) -> Result<Vec<CameraInfo>, ApiError> {
        Ok(self.get::<Cameras>("/api/face/cameras").await?.cameras)
    }

    /// Downloads the models of FluxTuber's own tracking; `exact` takes the larger one too.
    pub async fn fetch_face_models(self, exact: bool) -> Result<FaceView, ApiError> {
        self.post::<FaceView>("/api/face/models", serde_json::json!({ "exact": exact }))
            .await
    }

    /// Takes the head as it is now as sitting straight.
    pub async fn face_straight(self) -> Result<FaceView, ApiError> {
        self.post::<FaceView>("/api/face/straight", Value::Null)
            .await
    }
}
