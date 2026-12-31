//! What can go wrong while importing, and the notes an import leaves for the user.

use serde::Serialize;
use thiserror::Error;

use crate::godot::DecodeError;

/// The import could not produce an avatar.
///
/// The user interface translates [`ImportError::code`], not the `Display` text.
#[derive(Debug, Error)]
pub enum ImportError {
    /// None of the known formats matched.
    #[error("the file is not a .fluxtuber, PNGTuber Remix, PNGTuber Plus or RahiTuber avatar")]
    NotRecognised,
    /// Several avatars were sent at once; the import takes one.
    #[error("the import holds more than one avatar; send one at a time")]
    SeveralAvatars,
    /// A `.pngRemix` file is damaged.
    #[error("the PNGTuber Remix file is damaged: {0}")]
    BadRemix(String),
    /// A PNGTuber Plus save that could not be read.
    #[error("the PNGTuber Plus save is damaged: {0}")]
    BadPngtuberPlus(String),
    /// A drawing file (OpenRaster) is damaged.
    #[error("the drawing file is damaged: {0}")]
    BadDrawing(String),
    /// A RahiTuber layer file is damaged.
    #[error("the RahiTuber file is damaged: {0}")]
    BadRahiTuber(String),
    /// A picture named by the avatar was not sent along.
    #[error("the picture {0:?} is missing; add it to the import")]
    MissingPicture(String),
    /// After skipping what cannot be shown, nothing was left to draw.
    #[error("the avatar has no pictures that can be shown")]
    NothingToShow,
    /// The avatar is bigger than a FluxTuber canvas or has too many parts.
    #[error("the avatar is too large: {0}")]
    TooLarge(String),
    /// The result did not pass the `.fluxtuber` checks.
    #[error(transparent)]
    Format(#[from] fluxtuber_format::FormatError),
}

impl ImportError {
    /// Stable short name for translations in the user interface.
    pub fn code(&self) -> &'static str {
        match self {
            ImportError::NotRecognised => "not_recognised",
            ImportError::SeveralAvatars => "several_avatars",
            ImportError::BadRemix(_) => "bad_remix",
            ImportError::BadPngtuberPlus(_) => "bad_pngtuber_plus",
            ImportError::BadRahiTuber(_) => "bad_rahituber",
            ImportError::BadDrawing(_) => "bad_drawing",
            ImportError::MissingPicture(_) => "missing_picture",
            ImportError::NothingToShow => "nothing_to_show",
            ImportError::TooLarge(_) => "too_large",
            ImportError::Format(_) => "bad_result",
        }
    }

    /// The name of the missing picture, so the interface can say which file to add.
    pub fn missing_picture(&self) -> Option<&str> {
        match self {
            ImportError::MissingPicture(name) => Some(name),
            _ => None,
        }
    }
}

impl From<DecodeError> for ImportError {
    fn from(e: DecodeError) -> Self {
        ImportError::BadRemix(e.to_string())
    }
}

/// Something the import changed or left out. The avatar still works; the user should know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    /// The avatar has several states: the first is the avatar as drawn, the others became
    /// expressions that carry only which parts show.
    ExtraStatesIgnored,
    /// A part mirrors its children, which FluxTuber cannot do; it is drawn unmirrored.
    MirroredChildrenIgnored,
    /// A picture was turned by quarter turns; it is drawn unturned.
    QuarterTurnIgnored,
    /// A sprite sheet or animated picture is shown as one still picture or left out.
    AnimationIgnored,
    /// A part of a kind FluxTuber does not know is drawn as a plain picture.
    SpecialPartSimplified,
    /// A part followed the right stick, a gamepad's shoulder buttons or one pair of keys, which
    /// FluxTuber does not; it stands still.
    FollowInputIgnored,
    /// The part was stretched differently across and down; an average size is used.
    StretchAveraged,
    /// A part whose parent was missing was put at the top level.
    OrphanMoved,
    /// Physics links between layers (RahiTuber motion parents) are not imported.
    MotionLinksIgnored,
    /// Mouth shapes beyond open, closed and screaming (phonemes) are not imported.
    ExtraMouthShapesIgnored,
    /// A picture is not a PNG and was left out.
    PictureNotPng,
    /// Hidden layers of a drawing file (sketches, references) were left out.
    HiddenLayersSkipped,
    /// See-through groups of layers are drawn fully opaque (layers keep their own opacity).
    OpacityIgnored,
    /// Layers with a blend mode FluxTuber cannot draw are drawn normally (multiply, screen,
    /// add and overlay are kept).
    BlendModeIgnored,
    /// A normal map of another size than its picture, or not a PNG, was left out; a light
    /// lights that part evenly.
    NormalMapIgnored,
    /// A layer clipped to a folder or to several layers is clipped to one of their pictures at
    /// a time, the first that shows.
    ClipSimplified,
    /// Layers FluxTuber cannot read (filters, fills, vectors, clones, deeper colour) were left
    /// out.
    UnsupportedLayersSkipped,
    /// Masks on layers were not applied.
    MasksIgnored,
    /// Parts that a key showed and hid became toggles that start on; the keys themselves are
    /// the streamer's settings and are set again in the program.
    ToggleKeysNotKept,
}

/// One note for the user, with the part or picture it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning {
    /// What happened.
    pub code: WarningCode,
    /// The part, layer or picture name, as the other program called it.
    pub detail: String,
}

/// Collects warnings, keeping at most one per code and naming up to a few examples, so a
/// 40-part avatar with one recurring quirk gives one readable line instead of 40.
#[derive(Debug, Default)]
pub struct Warnings {
    items: Vec<Warning>,
}

/// How many example names one warning lists.
const EXAMPLES_PER_WARNING: usize = 3;

impl Warnings {
    /// Adds a note about `detail`.
    pub fn add(&mut self, code: WarningCode, detail: &str) {
        if let Some(existing) = self.items.iter_mut().find(|w| w.code == code) {
            let shown = existing.detail.split(", ").count();
            if shown < EXAMPLES_PER_WARNING && !existing.detail.is_empty() {
                existing.detail.push_str(", ");
                existing.detail.push_str(detail);
            } else if shown == EXAMPLES_PER_WARNING && !existing.detail.ends_with('…') {
                existing.detail.push_str(", …");
            }
            return;
        }
        self.items.push(Warning {
            code,
            detail: detail.to_owned(),
        });
    }

    /// The collected notes.
    pub fn into_vec(self) -> Vec<Warning> {
        self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_group_by_code() {
        let mut w = Warnings::default();
        for name in ["a", "b", "c", "d", "e"] {
            w.add(WarningCode::OrphanMoved, name);
        }
        w.add(WarningCode::PictureNotPng, "x");
        let v = w.into_vec();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].detail, "a, b, c, …");
    }
}
