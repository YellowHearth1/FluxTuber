//! The `.fluxtuber-effect` file: a zip with `effect.json` and the pictures and sounds the
//! effect needs (docs/effects/SPEC.md §3.1).
//!
//! Effect files are shared between strangers, so the reader treats every byte as hostile, as
//! the avatar reader does: sizes are checked against what is really decompressed, entry names
//! before anything is looked up, and every picture and sound by its first bytes.

use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::check::is_media;
use super::{EffectError, EffectManifest, read_manifest};
use crate::archive::{ImageKind, read_limited};
use crate::error::FormatError;

/// Name of the manifest entry.
pub const MANIFEST_NAME: &str = "effect.json";
/// Usual ending of an effect file's name.
pub const FILE_EXTENSION: &str = "fluxtuber-effect";
/// Largest effect file.
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
/// Largest picture after decompression.
pub const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
/// Largest sound after decompression.
pub const MAX_SOUND_BYTES: usize = 2 * 1024 * 1024;
/// Most entries in one file.
pub const MAX_ENTRIES: usize = 128;
/// Largest sum of all decompressed entries: every entry at its own limit stays far below.
const MAX_TOTAL_BYTES: usize = 128 * 1024 * 1024;

/// Kinds of sound the overlay plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundKind {
    /// Ogg with Vorbis or Opus inside.
    Ogg,
    /// MP3, with or without an ID3 tag.
    Mp3,
    /// WAV.
    Wav,
}

impl SoundKind {
    /// Recognises a sound by its first bytes.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"OggS") {
            Some(Self::Ogg)
        } else if bytes.starts_with(b"ID3")
            || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
        {
            Some(Self::Mp3)
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            Some(Self::Wav)
        } else {
            None
        }
    }

    /// MIME type for HTTP responses.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Ogg => "audio/ogg",
            Self::Mp3 => "audio/mpeg",
            Self::Wav => "audio/wav",
        }
    }
}

/// A picture or a sound inside an effect file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Picture(ImageKind),
    Sound(SoundKind),
}

impl MediaKind {
    /// What the bytes are, if the path's folder allows that kind: pictures live in `images/`,
    /// sounds in `sounds/`.
    pub fn of(path: &str, bytes: &[u8]) -> Option<Self> {
        if is_media(path, "images/") {
            ImageKind::sniff(bytes).map(Self::Picture)
        } else if is_media(path, "sounds/") {
            SoundKind::sniff(bytes).map(Self::Sound)
        } else {
            None
        }
    }

    /// MIME type for HTTP responses.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Picture(kind) => kind.mime(),
            Self::Sound(kind) => kind.mime(),
        }
    }
}

/// Why an effect file can not be used. [`EffectFileError::code`] is what the windows translate.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EffectFileError {
    #[error("the file is not a valid .fluxtuber-effect archive: {0}")]
    NotAnArchive(String),
    #[error("the file is too large: {0}")]
    TooLarge(String),
    #[error("the file contains an entry with a forbidden name: {0:?}")]
    ForbiddenEntry(String),
    #[error("{0:?} is not a picture or sound this program plays")]
    UnsupportedMedia(String),
    #[error("the file has no effect.json")]
    MissingManifest,
    #[error("the effect needs {0:?}, which is not in the file")]
    MissingMedia(String),
    #[error(transparent)]
    Manifest(#[from] EffectError),
}

impl EffectFileError {
    /// A stable code for this kind of problem.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotAnArchive(_) => "not_an_archive",
            Self::TooLarge(_) => "too_large",
            Self::ForbiddenEntry(_) => "forbidden_entry",
            Self::UnsupportedMedia(_) => "unsupported_media",
            Self::MissingManifest => "missing_manifest",
            Self::MissingMedia(_) => "missing_media",
            Self::Manifest(EffectError::NewerVersion { .. }) => "newer_version",
            Self::Manifest(_) => "bad_manifest",
        }
    }
}

impl From<FormatError> for EffectFileError {
    fn from(e: FormatError) -> Self {
        match e {
            FormatError::TooLarge(what) => Self::TooLarge(what),
            other => Self::NotAnArchive(other.to_string()),
        }
    }
}

/// A whole effect: the checked manifest, its exact bytes and every picture and sound.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectFile {
    pub manifest: EffectManifest,
    /// `effect.json` as it was read, so a saved file keeps its own formatting.
    pub manifest_bytes: Vec<u8>,
    /// Pictures and sounds by path (`images/…`, `sounds/…`).
    pub media: BTreeMap<String, Vec<u8>>,
}

impl EffectFile {
    /// Reads and checks a whole `.fluxtuber-effect` file.
    pub fn read(bytes: &[u8]) -> Result<Self, EffectFileError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(EffectFileError::TooLarge(format!(
                "more than {MAX_FILE_BYTES} bytes"
            )));
        }
        let mut zip = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| EffectFileError::NotAnArchive(e.to_string()))?;
        if zip.len() > MAX_ENTRIES {
            return Err(EffectFileError::TooLarge(format!(
                "more than {MAX_ENTRIES} entries"
            )));
        }
        let mut manifest_bytes = None;
        let mut media = BTreeMap::new();
        let mut total = 0usize;
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|e| EffectFileError::NotAnArchive(e.to_string()))?;
            let name = entry
                .name()
                .map_err(|e| EffectFileError::NotAnArchive(e.to_string()))?
                .into_owned();
            if entry.is_dir() {
                if name == "images/" || name == "sounds/" {
                    continue;
                }
                return Err(EffectFileError::ForbiddenEntry(name));
            }
            // Hidden entries (`.DS_Store`, `images/.x`) have no place in a shared file.
            if name.split('/').any(|part| part.starts_with('.')) {
                return Err(EffectFileError::ForbiddenEntry(name));
            }
            let limit = if name == MANIFEST_NAME {
                super::MAX_MANIFEST_BYTES
            } else if is_media(&name, "images/") {
                MAX_PICTURE_BYTES
            } else if is_media(&name, "sounds/") {
                MAX_SOUND_BYTES
            } else {
                return Err(EffectFileError::ForbiddenEntry(name));
            };
            let data = read_limited(&mut entry, limit, &name)?;
            total += data.len();
            if total > MAX_TOTAL_BYTES {
                return Err(EffectFileError::TooLarge(format!(
                    "unpacks to more than {MAX_TOTAL_BYTES} bytes"
                )));
            }
            if name == MANIFEST_NAME {
                if manifest_bytes.replace(data).is_some() {
                    return Err(EffectFileError::ForbiddenEntry(name));
                }
            } else {
                if MediaKind::of(&name, &data).is_none() {
                    return Err(EffectFileError::UnsupportedMedia(name));
                }
                if media.insert(name.clone(), data).is_some() {
                    return Err(EffectFileError::ForbiddenEntry(name));
                }
            }
        }
        let manifest_bytes = manifest_bytes.ok_or(EffectFileError::MissingManifest)?;
        let file = Self {
            manifest: read_manifest(&manifest_bytes)?,
            manifest_bytes,
            media,
        };
        file.check_media()?;
        Ok(file)
    }

    /// Every picture and sound the layers name must be in the file.
    fn check_media(&self) -> Result<(), EffectFileError> {
        for path in super::check(&self.manifest.json).media {
            if !self.media.contains_key(&path) {
                return Err(EffectFileError::MissingMedia(path));
            }
        }
        Ok(())
    }

    /// Writes the effect as a `.fluxtuber-effect` file. The same effect always gives the same
    /// bytes: the manifest first, then the media in name order, all with one fixed timestamp.
    pub fn write(&self) -> Result<Vec<u8>, EffectFileError> {
        read_manifest(&self.manifest_bytes)?;
        self.check_media()?;
        for (name, data) in &self.media {
            if MediaKind::of(name, data).is_none() {
                return Err(EffectFileError::UnsupportedMedia(name.clone()));
            }
        }
        let werr = |e: zip::result::ZipError| EffectFileError::NotAnArchive(e.to_string());
        let ioerr = |e: std::io::Error| EffectFileError::NotAnArchive(e.to_string());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(MANIFEST_NAME, deflated).map_err(werr)?;
        zip.write_all(&self.manifest_bytes).map_err(ioerr)?;
        for (name, data) in &self.media {
            // WAV is raw sound and shrinks well; the other kinds are compressed already.
            let wav = matches!(
                MediaKind::of(name, data),
                Some(MediaKind::Sound(SoundKind::Wav))
            );
            zip.start_file(name.as_str(), if wav { deflated } else { stored })
                .map_err(werr)?;
            zip.write_all(data).map_err(ioerr)?;
        }
        let bytes = zip.finish().map_err(werr)?.into_inner();
        if bytes.len() > MAX_FILE_BYTES {
            return Err(EffectFileError::TooLarge(format!(
                "more than {MAX_FILE_BYTES} bytes"
            )));
        }
        Ok(bytes)
    }

    /// The same effect with another id, for imports that clash with an effect already there.
    pub fn with_id(&self, id: &str) -> Result<Self, EffectFileError> {
        let mut json = self.manifest.json.clone();
        json["id"] = serde_json::Value::String(id.to_owned());
        let manifest_bytes = serde_json::to_vec_pretty(&json)
            .map_err(|e| EffectFileError::Manifest(EffectError::NotJson(e.to_string())))?;
        Ok(Self {
            manifest: read_manifest(&manifest_bytes)?,
            manifest_bytes,
            media: self.media.clone(),
        })
    }
}

/// A short fingerprint of a file's bytes (16 hex digits, 64-bit FNV-1a). It changes when the
/// effect changes, so caches can key on it; it is not a security check.
pub fn revision(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests;
