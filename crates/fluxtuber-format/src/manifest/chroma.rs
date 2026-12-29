//! The chroma key of an avatar whose pictures were drawn on a coloured background.

use serde::{Deserialize, Serialize};

use crate::error::{FormatError, Result};

/// Chroma key: pixels close to `color` become transparent. The pictures in the file stay as
/// they were drawn, so the setting can be changed at any time.
///
/// Colours are compared by their Cb/Cr chroma (BT.709), so shadows on a green screen are
/// removed as well as its bright parts. All three numbers are on the same 0..1 scale as that
/// chroma distance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChromaKey {
    /// Background colour as `#rrggbb`.
    pub color: String,
    /// Pixels closer than this to the key colour disappear completely.
    #[serde(default = "default_similarity")]
    pub similarity: f32,
    /// Width of the soft edge after `similarity`, where pixels fade in.
    #[serde(default = "default_smoothness")]
    pub smoothness: f32,
    /// Width of the band after `similarity` where leftover background tint is greyed out.
    #[serde(default = "default_spill")]
    pub spill: f32,
}

/// Default for [`ChromaKey::similarity`]; removes a typical evenly lit green screen.
pub const DEFAULT_CHROMA_SIMILARITY: f32 = 0.4;
/// Default for [`ChromaKey::smoothness`]; a thin soft edge without a visible halo.
pub const DEFAULT_CHROMA_SMOOTHNESS: f32 = 0.08;
/// Default for [`ChromaKey::spill`]; greys out a faint green fringe.
pub const DEFAULT_CHROMA_SPILL: f32 = 0.1;

fn default_similarity() -> f32 {
    DEFAULT_CHROMA_SIMILARITY
}

fn default_smoothness() -> f32 {
    DEFAULT_CHROMA_SMOOTHNESS
}

fn default_spill() -> f32 {
    DEFAULT_CHROMA_SPILL
}

impl ChromaKey {
    /// Green screen with the default settings.
    pub fn green() -> Self {
        Self {
            color: "#00ff00".into(),
            similarity: DEFAULT_CHROMA_SIMILARITY,
            smoothness: DEFAULT_CHROMA_SMOOTHNESS,
            spill: DEFAULT_CHROMA_SPILL,
        }
    }

    /// Checks the colour and the ranges.
    pub fn validate(&self) -> Result<()> {
        let hex = self.color.strip_prefix('#').unwrap_or_default();
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(FormatError::InvalidValue(
                "chroma_key.color must look like #00ff00".into(),
            ));
        }
        let numbers = [self.similarity, self.smoothness, self.spill];
        if numbers.iter().any(|n| !(0.0..=1.0).contains(n)) {
            return Err(FormatError::InvalidValue(
                "chroma_key numbers must be between 0 and 1".into(),
            ));
        }
        Ok(())
    }
}
