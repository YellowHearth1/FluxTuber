//! The microphone inside the program, as the server's `/api/local-mic` shows it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ApiError, Client};

/// A microphone the system offers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MicDevice {
    pub id: String,
    pub name: String,
}

/// The streamer's choices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalMicSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub person: Option<String>,
    #[serde(default)]
    pub device: Option<String>,
    #[serde(default = "threshold")]
    pub threshold: f64,
    #[serde(default = "hold_ms")]
    pub hold_ms: u32,
    #[serde(default)]
    pub push_to_talk: bool,
}

fn threshold() -> f64 {
    0.35
}

fn hold_ms() -> u32 {
    300
}

impl Default for LocalMicSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            person: None,
            device: None,
            threshold: threshold(),
            hold_ms: hold_ms(),
            push_to_talk: false,
        }
    }
}

/// Where listening stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LocalMicStatus {
    #[serde(default)]
    pub listening: bool,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Everything about the microphone in the program.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct LocalMicView {
    /// This server was built with the microphone.
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub devices: Vec<MicDevice>,
    #[serde(default)]
    pub settings: LocalMicSettings,
    #[serde(default)]
    pub status: LocalMicStatus,
    /// The latest loudness, 0 to 1.
    #[serde(default)]
    pub level: f32,
}

impl Client {
    /// Reads the microphone in the program.
    pub async fn local_mic(self) -> Result<LocalMicView, ApiError> {
        self.get::<LocalMicView>("/api/local-mic").await
    }

    /// Saves its settings; the server listens again with them.
    pub async fn set_local_mic(self, settings: LocalMicSettings) -> Result<(), ApiError> {
        let body = serde_json::to_value(&settings).unwrap_or(Value::Null);
        self.put::<Value>("/api/local-mic", body).await.map(|_| ())
    }
}
