//! Effect files: what a viewer's reward does to an avatar on stream, described as data instead
//! of code (docs/effects/SPEC.md). This module reads and checks the manifest (`effect.json`),
//! reads and writes the `.fluxtuber-effect` file around it and holds the eight built-in effects.

pub mod check;
pub mod container;
pub mod picture_size;
pub mod roll;
pub mod weight;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use check::{EASINGS, Problem, Report, check};
pub use container::{EffectFile, EffectFileError, MediaKind, SoundKind, revision};
pub use picture_size::{PictureSize, picture_size};
pub use weight::{Heaviest, Weight, WeightReport, weigh, weigh_json};

/// The `format` value of every effect manifest.
pub const FORMAT_ID: &str = "fluxtuber-effect";
/// The newest manifest version this reader understands.
pub const FORMAT_VERSION: u64 = 1;
/// Largest manifest, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 256 * 1024;

/// A text in one language, or in several (`{ "uk": …, "en": … }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LocalText {
    Plain(String),
    ByLanguage(BTreeMap<String, String>),
}

impl LocalText {
    /// The text in `lang`, else English, else any language there is.
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::ByLanguage(by) => by
                .get(lang)
                .or_else(|| by.get("en"))
                .or_else(|| by.values().next())
                .map_or("", String::as_str),
        }
    }
}

/// What kind of number a parameter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    /// 0–100.
    Percent,
    Integer,
    Number,
    /// Stored in seconds; fields ending in `_ms` multiply it by 1000.
    Seconds,
}

/// A knob a reward rule may set for this effect, such as how often a throw hits (SPEC §3.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Param {
    pub key: String,
    pub kind: ParamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    pub default: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<LocalText>,
}

impl Param {
    /// The allowed range.
    pub fn range(&self) -> (f64, f64) {
        match self.kind {
            ParamKind::Percent => (0.0, 100.0),
            _ => (
                self.min.unwrap_or(self.default),
                self.max.unwrap_or(self.default),
            ),
        }
    }
}

/// A checked effect manifest. The layers stay as JSON: the overlay plays them.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectManifest {
    pub id: String,
    pub name: LocalText,
    pub author: String,
    pub params: Vec<Param>,
    /// The whole manifest as read.
    pub json: Value,
}

/// Why a manifest can not be used.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EffectError {
    #[error("the effect manifest is larger than {MAX_MANIFEST_BYTES} bytes")]
    TooBig,
    #[error("the effect manifest is not JSON: {0}")]
    NotJson(String),
    #[error("made by a newer FluxTuber (effect format {found}, this one reads {FORMAT_VERSION})")]
    NewerVersion { found: u64 },
    #[error("{}", describe(.0))]
    Invalid(Vec<Problem>),
}

fn describe(problems: &[Problem]) -> String {
    let first = problems
        .first()
        .map_or_else(String::new, |p| format!("{}: {}", p.at, p.what));
    match problems.len() {
        1 => first,
        n => format!("{first} (and {} more)", n - 1),
    }
}

#[derive(Deserialize)]
struct Head {
    id: String,
    name: LocalText,
    #[serde(default)]
    author: String,
    #[serde(default)]
    params: Vec<Param>,
}

/// Reads and checks an effect manifest.
pub fn read_manifest(bytes: &[u8]) -> Result<EffectManifest, EffectError> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(EffectError::TooBig);
    }
    let json: Value =
        serde_json::from_slice(bytes).map_err(|e| EffectError::NotJson(e.to_string()))?;
    // A newer file is reported before anything else, as for avatar files.
    if let Some(found) = json.get("format_version").and_then(Value::as_u64)
        && found > FORMAT_VERSION
        && json.get("format").and_then(Value::as_str) == Some(FORMAT_ID)
    {
        return Err(EffectError::NewerVersion { found });
    }
    let report = check(&json);
    if !report.problems.is_empty() {
        return Err(EffectError::Invalid(report.problems));
    }
    let head: Head = serde_json::from_value(json.clone()).map_err(|e| {
        EffectError::Invalid(vec![Problem {
            at: String::new(),
            what: e.to_string(),
        }])
    })?;
    Ok(EffectManifest {
        id: head.id,
        name: head.name,
        author: head.author,
        params: head.params,
        json,
    })
}

/// The ids of the built-in effects, in the order lists show them.
pub const BUILTIN_IDS: [&str; 8] = [
    "shake", "spin", "jump", "grow", "hearts", "tomato", "bonk", "pet",
];

const BUILTIN_FILES: [&str; 8] = [
    include_str!("../../../docs/effects/builtin/shake.json"),
    include_str!("../../../docs/effects/builtin/spin.json"),
    include_str!("../../../docs/effects/builtin/jump.json"),
    include_str!("../../../docs/effects/builtin/grow.json"),
    include_str!("../../../docs/effects/builtin/hearts.json"),
    include_str!("../../../docs/effects/builtin/tomato.json"),
    include_str!("../../../docs/effects/builtin/bonk.json"),
    include_str!("../../../docs/effects/builtin/pet.json"),
];

/// The built-in effects, read once. They are checked by the tests, so reading can not fail.
pub fn builtins() -> &'static [EffectManifest] {
    static ALL: OnceLock<Vec<EffectManifest>> = OnceLock::new();
    ALL.get_or_init(|| {
        BUILTIN_FILES
            .iter()
            .filter_map(|text| read_manifest(text.as_bytes()).ok())
            .collect()
    })
}

/// A built-in effect by id.
pub fn builtin(id: &str) -> Option<&'static EffectManifest> {
    builtins().iter().find(|e| e.id == id)
}

#[cfg(test)]
mod tests;
