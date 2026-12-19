//! Brings avatars from other PNGTuber programs into FluxTuber.
//!
//! Supported today: PNGTuber Remix (`.pngRemix`) and RahiTuber layer sets (`.xml` with their
//! pictures). Both become ordinary `.fluxtuber` rigs. Whatever FluxTuber cannot show yet is left
//! out and reported as a [`Warning`], so the user knows what changed.
//!
//! Neither program's code is used: the importers follow the files' observable structure.

pub mod bundle;
pub mod error;
pub mod godot;
pub mod png;
pub mod rahituber;
pub mod remix;
mod rig;

pub use bundle::{Source, import_any};
pub use error::{ImportError, Warning, WarningCode};

use fluxtuber_format::AvatarArchive;

/// The result of an import.
#[derive(Debug)]
pub struct Imported {
    /// The new avatar, already checked like any `.fluxtuber` file.
    pub archive: AvatarArchive,
    /// What was changed or left out.
    pub warnings: Vec<Warning>,
}
