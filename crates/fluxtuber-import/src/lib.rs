//! Brings avatars from other PNGTuber programs and layered drawings into FluxTuber.
//!
//! Supported today: PNGTuber Remix (`.pngRemix`), PNGTuber Plus saves (`.save`), RahiTuber
//! layer sets (`.xml` with their pictures), Krita drawings (`.kra`) and OpenRaster drawings (`.ora`, saved by Krita, GIMP and
//! MyPaint) and layered PSD drawings (`.psd`). All become ordinary `.fluxtuber` rigs. Whatever FluxTuber cannot show yet is left
//! out and reported as a [`Warning`], so the user knows what changed.
//!
//! No other program's code is used: the importers follow the files' observable structure.

pub mod bundle;
mod drag;
mod drawn;
pub mod error;
pub mod godot;
pub mod kra;
mod layered;
pub mod ora;
pub mod png;
pub mod pngtuber_plus;
pub mod psd;
pub mod rahituber;
pub mod remix;
pub mod report;
mod rig;
pub mod shrink;
pub mod trim;

#[cfg(test)]
mod damaged;
pub use bundle::{Source, import_any};
pub use error::{ImportError, Warning, WarningCode};
pub use report::{FoundPart, found_parts};
pub use shrink::{ShrinkError, Shrunk, shrink};
pub use trim::{Trimmed, trim_rig};

use fluxtuber_format::AvatarArchive;

/// The result of an import.
#[derive(Debug)]
pub struct Imported {
    /// The new avatar, already checked like any `.fluxtuber` file.
    pub archive: AvatarArchive,
    /// What was changed or left out.
    pub warnings: Vec<Warning>,
}
