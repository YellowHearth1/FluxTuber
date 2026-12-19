//! Reading and writing the `.fluxtuber` zip archive.
//!
//! Layout (see `docs/FORMAT.md`):
//!
//! ```text
//! fluxtuber.json      the manifest
//! images/<name>       pictures (PNG, GIF or WebP), referenced from the manifest
//! ```
//!
//! Avatar files come from friends and strangers, so the reader treats every byte as hostile:
//! sizes are checked against what is actually decompressed, not what the archive claims, and
//! entry names are checked before anything is looked up.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{FormatError, Result};
use crate::manifest::Manifest;

/// Name of the manifest entry.
pub const MANIFEST_NAME: &str = "fluxtuber.json";

/// Folder that holds every picture.
pub const IMAGES_DIR: &str = "images/";

/// Largest `.fluxtuber` file. A 4K rig with 60 parts stays well under this.
pub const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;

/// Largest manifest. Even 512 parts take far less than this.
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;

/// Largest single picture after decompression. A full 4K RGBA PNG is about 33 MB raw, but PNG
/// compresses the transparent space around a drawing well; 32 MiB of PNG is already huge.
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Largest sum of all decompressed entries. Stops zip bombs.
pub const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;

/// Most entries in one archive: [`crate::manifest::MAX_PARTS`] pictures plus spare room.
pub const MAX_ENTRIES: usize = 1024;

/// Longest entry name in bytes.
pub const MAX_NAME_BYTES: usize = 200;

/// A whole avatar: the manifest and the bytes of every picture.
#[derive(Debug, Clone, PartialEq)]
pub struct AvatarArchive {
    /// The parsed and checked manifest.
    pub manifest: Manifest,
    /// Picture bytes by path inside the archive (`images/...`).
    pub images: BTreeMap<String, Vec<u8>>,
}

/// Kinds of picture the overlay can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// PNG or APNG.
    Png,
    /// GIF.
    Gif,
    /// WebP.
    Webp,
}

impl ImageKind {
    /// Recognises a picture by its first bytes.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
        if bytes.starts_with(PNG) {
            Some(Self::Png)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else {
            None
        }
    }

    /// MIME type for HTTP responses.
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }
}

/// Checks a picture path: `images/` followed by safe characters, no `..`, no hidden files.
pub fn check_image_name(name: &str) -> Result<()> {
    let forbidden = || Err(FormatError::ForbiddenEntry(name.to_owned()));
    let Some(rest) = name.strip_prefix(IMAGES_DIR) else {
        return forbidden();
    };
    if rest.is_empty() || name.len() > MAX_NAME_BYTES {
        return forbidden();
    }
    let safe = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/');
    if !rest.bytes().all(safe) {
        return forbidden();
    }
    if rest
        .split('/')
        .any(|seg| seg.is_empty() || seg.starts_with('.'))
    {
        return forbidden();
    }
    Ok(())
}

impl AvatarArchive {
    /// Reads and checks a whole `.fluxtuber` file.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(FormatError::TooLarge(format!(
                "more than {MAX_ARCHIVE_BYTES} bytes"
            )));
        }
        let mut zip = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| FormatError::NotAnArchive(e.to_string()))?;
        if zip.len() > MAX_ENTRIES {
            return Err(FormatError::TooLarge(format!(
                "more than {MAX_ENTRIES} entries"
            )));
        }

        let mut manifest_bytes = None;
        let mut images = BTreeMap::new();
        let mut total = 0usize;
        for index in 0..zip.len() {
            let mut entry = zip
                .by_index(index)
                .map_err(|e| FormatError::NotAnArchive(e.to_string()))?;
            // zip 9 refuses names that are not valid UTF-8; such a file cannot be ours.
            let name = entry
                .name()
                .map_err(|e| FormatError::NotAnArchive(e.to_string()))?
                .into_owned();
            if entry.is_dir() {
                // Directory entries carry no data; only `images/` is allowed.
                if name == IMAGES_DIR {
                    continue;
                }
                return Err(FormatError::ForbiddenEntry(name));
            }
            let limit = if name == MANIFEST_NAME {
                MAX_MANIFEST_BYTES
            } else {
                check_image_name(&name)?;
                MAX_IMAGE_BYTES
            };
            let data = read_limited(&mut entry, limit, &name)?;
            total += data.len();
            if total > MAX_TOTAL_BYTES {
                return Err(FormatError::TooLarge(format!(
                    "unpacks to more than {MAX_TOTAL_BYTES} bytes"
                )));
            }
            if name == MANIFEST_NAME {
                if manifest_bytes.replace(data).is_some() {
                    return Err(FormatError::ForbiddenEntry(name));
                }
            } else {
                if ImageKind::sniff(&data).is_none() {
                    return Err(FormatError::UnsupportedImage(name));
                }
                if images.insert(name.clone(), data).is_some() {
                    return Err(FormatError::ForbiddenEntry(name));
                }
            }
        }

        let manifest = Manifest::from_json(&manifest_bytes.ok_or(FormatError::MissingManifest)?)?;
        for path in manifest.image_paths() {
            if !images.contains_key(path) {
                return Err(FormatError::MissingImage(path.to_owned()));
            }
        }
        Ok(Self { manifest, images })
    }

    /// Writes the avatar as a `.fluxtuber` file.
    ///
    /// The output is deterministic: the manifest comes first, pictures follow in name order and
    /// every entry has the same fixed timestamp, so the same avatar always gives the same bytes.
    pub fn write(&self) -> Result<Vec<u8>> {
        self.manifest.validate()?;
        for path in self.manifest.image_paths() {
            if !self.images.contains_key(path) {
                return Err(FormatError::MissingImage(path.to_owned()));
            }
        }
        for (name, data) in &self.images {
            check_image_name(name)?;
            if ImageKind::sniff(data).is_none() {
                return Err(FormatError::UnsupportedImage(name.clone()));
            }
        }

        let werr = |e: zip::result::ZipError| FormatError::Write(e.to_string());
        let ioerr = |e: std::io::Error| FormatError::Write(e.to_string());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        // The JSON is small and compresses well; pictures are already compressed, so storing them
        // keeps writing fast and the result identical across zlib versions.
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(MANIFEST_NAME, deflated).map_err(werr)?;
        zip.write_all(&self.manifest.to_json()?).map_err(ioerr)?;
        for (name, data) in &self.images {
            zip.start_file(name.as_str(), stored).map_err(werr)?;
            zip.write_all(data).map_err(ioerr)?;
        }
        let bytes = zip.finish().map_err(werr)?.into_inner();
        if bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(FormatError::TooLarge(format!(
                "more than {MAX_ARCHIVE_BYTES} bytes"
            )));
        }
        Ok(bytes)
    }
}

/// Reads at most `limit` bytes; one byte more means the entry is too large, whatever its header
/// claims.
pub(crate) fn read_limited(entry: &mut impl Read, limit: usize, name: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    entry
        .take(cap)
        .read_to_end(&mut data)
        .map_err(|e| FormatError::NotAnArchive(format!("{name}: {e}")))?;
    if data.len() > limit {
        return Err(FormatError::TooLarge(format!(
            "{name} is larger than {limit} bytes"
        )));
    }
    Ok(data)
}
