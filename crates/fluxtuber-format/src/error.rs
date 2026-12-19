//! Errors returned while reading or writing a `.fluxtuber` file.
//!
//! Every variant carries enough detail to tell a beginner, in plain words, what is wrong with
//! the file. The user interface translates the variant, not the `Display` text.

use thiserror::Error;

/// Something is wrong with an avatar file.
#[derive(Debug, Error)]
pub enum FormatError {
    /// The bytes are not a zip archive, or the archive is damaged.
    #[error("the file is not a valid .fluxtuber archive: {0}")]
    NotAnArchive(String),

    /// The archive has no `fluxtuber.json`.
    #[error("the archive has no fluxtuber.json manifest")]
    MissingManifest,

    /// `fluxtuber.json` is not valid JSON or does not match the schema.
    #[error("fluxtuber.json is not valid: {0}")]
    BadManifest(String),

    /// The `format` field is not `fluxtuber-avatar`.
    #[error("this is not a FluxTuber avatar file (format is {0:?})")]
    WrongFormat(String),

    /// The file was made by a newer FluxTuber.
    #[error("the file uses format version {found}, this program understands up to {supported}")]
    UnsupportedVersion {
        /// Version written in the file.
        found: u32,
        /// Newest version this build can read.
        supported: u32,
    },

    /// A value in the manifest is out of its allowed range.
    #[error("invalid value in fluxtuber.json: {0}")]
    InvalidValue(String),

    /// An entry name in the archive is unsafe or not allowed.
    #[error("the archive contains a file with a forbidden name: {0:?}")]
    ForbiddenEntry(String),

    /// The manifest refers to an image that is not in the archive.
    #[error("the manifest refers to a missing image: {0:?}")]
    MissingImage(String),

    /// An image is not PNG, GIF or WebP.
    #[error("{0:?} is not a PNG, GIF or WebP picture")]
    UnsupportedImage(String),

    /// The archive or one of its files is larger than allowed.
    #[error("the file is too large: {0}")]
    TooLarge(String),

    /// Writing the archive failed.
    #[error("could not write the archive: {0}")]
    Write(String),
}

/// Short alias used across the crate.
pub type Result<T> = std::result::Result<T, FormatError>;
