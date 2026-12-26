//! Face tracking on the server (`/api/face`, server face.rs): a face tracker such as
//! OpenSeeFace watches the camera, and one person's avatar follows the face.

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

    /// Takes the head as it is now as sitting straight.
    pub async fn face_straight(self) -> Result<FaceView, ApiError> {
        self.post::<FaceView>("/api/face/straight", Value::Null)
            .await
    }
}
