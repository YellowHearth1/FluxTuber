//! The portable FluxTuber avatar file (`.fluxtuber`).
//!
//! One file holds a whole avatar, so a friend can draw a character once and send it to any
//! streamer. The file is an ordinary zip archive with a JSON manifest and pictures; the full
//! description is in `docs/FORMAT.md`. The `effect` module reads effect files, which say what a
//! viewer's reward does on stream (`docs/effects/SPEC.md`).

pub mod archive;
pub mod backup;
pub mod builder;
pub mod costume;
pub mod effect;
pub mod error;
pub mod expression;
pub mod manifest;
pub mod names;

pub use archive::{AvatarArchive, ImageKind, check_image_name};
pub use costume::{Anchors, Costume, CostumeFrames, Point, Rect};
pub use error::{FormatError, Result};
pub use expression::{Expression, Toggle};
pub use manifest::{
    AvatarBody, Blend, Blink, Bounce, BounceKind, Breathe, Canvas, ChromaKey, Effects, FORMAT_ID,
    FORMAT_VERSION, Frames, Hop, Light, LightBlend, Look, MAX_LOOK_TURN, Manifest, Part, Rig, Rock,
    Scream, Sheet, Spin, Twist, Visibility, Vowel, Wobble,
};
