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
    /// The streamer's own vowels.
    #[serde(default)]
    pub vowels: VowelView,
    /// Measuring the quiet for the threshold.
    #[serde(default)]
    pub quiet: QuietView,
}

/// Measuring the quiet: a few seconds of silence set the threshold.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct QuietView {
    #[serde(default)]
    pub measuring: bool,
    /// How the last measuring ended.
    #[serde(default)]
    pub last: Option<QuietMeasured>,
}

/// The threshold one measuring gave.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct QuietMeasured {
    pub threshold: f64,
}

/// Storing the streamer's own vowels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct VowelView {
    /// The vowel being stored now.
    #[serde(default)]
    pub storing: Option<fluxtuber_format::Vowel>,
    /// How the last storing ended.
    #[serde(default)]
    pub last: Option<VowelStored>,
    /// The vowels stored so far.
    #[serde(default)]
    pub stored: Vec<fluxtuber_format::Vowel>,
}

/// How one storing ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct VowelStored {
    pub vowel: fluxtuber_format::Vowel,
    /// `false` when no voice came in time.
    pub ok: bool,
}

impl Client {
    /// Reads the microphone in the program.
    pub async fn local_mic(self) -> Result<LocalMicView, ApiError> {
        self.get::<LocalMicView>("/api/local-mic").await
    }

    /// Stores a vowel from the next second of voice.
    pub async fn store_vowel(self, vowel: fluxtuber_format::Vowel) -> Result<(), ApiError> {
        let path = format!("/api/local-mic/vowels/{}", vowel.letter());
        self.post::<Value>(&path, Value::Null).await.map(|_| ())
    }

    /// Sets the threshold from the next seconds of quiet.
    pub async fn measure_quiet(self) -> Result<(), ApiError> {
        self.post::<Value>("/api/local-mic/quiet", Value::Null)
            .await
            .map(|_| ())
    }

    /// Back to the usual vowels.
    pub async fn clear_vowels(self) -> Result<(), ApiError> {
        let url = format!("{}/api/local-mic/vowels", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Saves its settings; the server listens again with them.
    pub async fn set_local_mic(self, settings: LocalMicSettings) -> Result<(), ApiError> {
        let body = serde_json::to_value(&settings).unwrap_or(Value::Null);
        self.put::<Value>("/api/local-mic", body).await.map(|_| ())
    }
}
