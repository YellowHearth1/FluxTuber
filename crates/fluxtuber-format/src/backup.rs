//! A copy of the streamer's settings in one file (`.fluxtuber-backup`), for moving to another
//! computer or keeping safe: who is on the list, the reward rules, the Fluxer address, every
//! avatar and every effect. Passwords and keys are never in it: sign-ins to Twitch,
//! SyrnykCast and Fluxer stay on the computer they were made on and are made again after a
//! restore.
//!
//! The file is a zip with `fluxtuber-backup.json` (format and version) and the copied files
//! under the same names as in the data folder. Only the names in [`allowed`] are ever written
//! or read back, so a file made by hand can not put anything else into the data folder.

use std::io::{Cursor, Read, Write};

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::archive::{MAX_ENTRIES, MAX_NAME_BYTES, read_limited};
use crate::error::FormatError;

/// Something is wrong with a backup, or it could not be made.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// Not a zip, damaged, or without the FluxTuber backup marker.
    #[error("this is not a FluxTuber backup: {0}")]
    NotABackup(String),
    /// Made by a newer FluxTuber.
    #[error("the backup was made by a newer FluxTuber (version {0})")]
    Newer(u32),
    /// Too big, or too many files.
    #[error("the backup is too large: {0}")]
    TooLarge(String),
    /// A file that does not belong in a backup was handed in to be written.
    #[error("{0:?} does not belong in a backup")]
    Forbidden(String),
    /// Writing failed.
    #[error("could not write the backup: {0}")]
    Write(String),
}

impl From<FormatError> for BackupError {
    fn from(e: FormatError) -> Self {
        match e {
            FormatError::TooLarge(m) => Self::TooLarge(m),
            other => Self::NotABackup(other.to_string()),
        }
    }
}

/// Short alias for this module.
pub type Result<T> = std::result::Result<T, BackupError>;

/// Files by their path in the data folder.
pub type Files = Vec<(String, Vec<u8>)>;

/// The `format` field of the marker file.
pub const BACKUP_FORMAT: &str = "fluxtuber-backup";
/// The newest version this program writes and reads.
pub const BACKUP_VERSION: u32 = 1;
/// The marker file at the top of every backup.
pub const MARKER_NAME: &str = "fluxtuber-backup.json";
/// Settings files copied as they are.
pub const SETTINGS_FILES: [&str; 3] = ["roster.json", "redeems.json", "fluxer.json"];
/// Folders whose files of one kind are copied: avatars and effects.
pub const FOLDERS: [(&str, &str); 2] =
    [("avatars", ".fluxtuber"), ("effects", ".fluxtuber-effect")];
/// The largest backup read back: every avatar and effect together.
pub const MAX_BACKUP_BYTES: usize = 1024 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    format: String,
    format_version: u32,
}

/// Whether a path inside the data folder belongs in a backup: one of [`SETTINGS_FILES`], or a
/// plain file name with the right ending right inside one of [`FOLDERS`]. Secrets, other files
/// and anything with `..`, a backslash or a deeper folder never do.
pub fn allowed(path: &str) -> bool {
    if SETTINGS_FILES.contains(&path) {
        return true;
    }
    let Some((folder, name)) = path.split_once('/') else {
        return false;
    };
    FOLDERS.iter().any(|(dir, ending)| {
        folder == *dir
            && name.len() > ending.len()
            && name.ends_with(ending)
            && name.len() <= MAX_NAME_BYTES
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && !name.contains("..")
    })
}

/// Writes a backup of these files (paths as in the data folder). A path that [`allowed`]
/// refuses is an error, so nothing unexpected is ever copied out.
pub fn write(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    if files.len() >= MAX_ENTRIES {
        return Err(BackupError::TooLarge(format!(
            "more than {MAX_ENTRIES} files"
        )));
    }
    let werr = |e: zip::result::ZipError| BackupError::Write(e.to_string());
    let ioerr = |e: std::io::Error| BackupError::Write(e.to_string());
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let marker = Marker {
        format: BACKUP_FORMAT.into(),
        format_version: BACKUP_VERSION,
    };
    zip.start_file(MARKER_NAME, deflated).map_err(werr)?;
    let marker =
        serde_json::to_vec_pretty(&marker).map_err(|e| BackupError::Write(e.to_string()))?;
    zip.write_all(&marker).map_err(ioerr)?;
    for (path, data) in files {
        if !allowed(path) {
            return Err(BackupError::Forbidden(path.clone()));
        }
        // Avatars and effects are zips already; settings are small text.
        let options = if path.ends_with(".json") {
            deflated
        } else {
            stored
        };
        zip.start_file(path.as_str(), options).map_err(werr)?;
        zip.write_all(data).map_err(ioerr)?;
    }
    Ok(zip.finish().map_err(werr)?.into_inner())
}

/// Reads a backup back: the files it holds, by their path in the data folder. Files whose
/// names [`allowed`] refuses are left out and counted in the second value, never written.
pub fn read(bytes: &[u8]) -> Result<(Files, usize)> {
    if bytes.len() > MAX_BACKUP_BYTES {
        return Err(BackupError::TooLarge(format!(
            "more than {MAX_BACKUP_BYTES} bytes"
        )));
    }
    let not_zip = |e: zip::result::ZipError| BackupError::NotABackup(e.to_string());
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(not_zip)?;
    if zip.len() > MAX_ENTRIES {
        return Err(BackupError::TooLarge(format!(
            "more than {MAX_ENTRIES} files"
        )));
    }
    let marker = {
        let mut entry = zip
            .by_name(MARKER_NAME)
            .map_err(|_| BackupError::NotABackup(format!("{MARKER_NAME} is missing")))?;
        read_limited(&mut entry, 4096, MARKER_NAME)?
    };
    let marker: Marker =
        serde_json::from_slice(&marker).map_err(|e| BackupError::NotABackup(e.to_string()))?;
    if marker.format != BACKUP_FORMAT {
        return Err(BackupError::NotABackup(format!(
            "format is {:?}",
            marker.format
        )));
    }
    if marker.format_version > BACKUP_VERSION {
        return Err(BackupError::Newer(marker.format_version));
    }
    let mut files = Vec::new();
    let mut skipped = 0;
    let mut total = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(not_zip)?;
        let name = entry.name().map_err(not_zip)?.into_owned();
        if name == MARKER_NAME || entry.is_dir() {
            continue;
        }
        if !allowed(&name) {
            skipped += 1;
            continue;
        }
        let data = read_limited(
            &mut entry,
            MAX_BACKUP_BYTES - total.min(MAX_BACKUP_BYTES),
            &name,
        )?;
        total += data.len();
        files.push((name, data));
    }
    Ok((files, skipped))
}

/// Reads from anything that gives bytes, for callers that hold a file rather than bytes.
pub fn read_from(mut input: impl Read) -> Result<(Files, usize)> {
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(MAX_BACKUP_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| BackupError::NotABackup(e.to_string()))?;
    read(&bytes)
}

#[cfg(test)]
mod tests;
