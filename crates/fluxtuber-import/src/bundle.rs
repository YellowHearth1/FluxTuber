//! One entry point for every kind of import: works out what the bytes are and converts them.
//!
//! The control page sends either a single file or, when the user picked several files (a
//! RahiTuber `.xml` with its pictures), a plain zip of them. A zip is only a carrier here: file
//! names inside it are used for matching and never as paths on disk.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use fluxtuber_format::AvatarArchive;
use fluxtuber_format::archive::{MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_IMAGE_BYTES, MAX_TOTAL_BYTES};
use zip::ZipArchive;

use crate::error::ImportError;
use crate::{Imported, kra, ora, pngtuber_plus, psd, rahituber, remix};

/// The four bytes every zip file starts with.
const ZIP_MAGIC: &[u8; 4] = b"PK\x03\x04";

/// What kind of avatar the bytes held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Already a `.fluxtuber` file.
    Fluxtuber,
    /// PNGTuber Remix.
    Remix,
    /// A PNGTuber Plus save.
    PngtuberPlus,
    /// RahiTuber.
    Rahituber,
    /// A layered drawing in OpenRaster, as Krita, GIMP and MyPaint save it.
    Openraster,
    /// A drawing saved by Krita in its own format.
    Krita,
    /// A layered PSD drawing.
    Psd,
}

/// Converts whatever was sent. `name` is used when the avatar file carries no name of its own.
pub fn import_any(bytes: &[u8], name: &str) -> Result<(Source, Imported), ImportError> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(ImportError::TooLarge(format!(
            "more than {MAX_ARCHIVE_BYTES} bytes"
        )));
    }
    if bytes.starts_with(ZIP_MAGIC) {
        return import_zip(bytes, name);
    }
    if psd::looks_like_psd(bytes) {
        return Ok((Source::Psd, psd::import(bytes, name)?));
    }
    if remix::looks_like_remix(bytes) {
        return Ok((Source::Remix, remix::import(bytes, name)?));
    }
    if pngtuber_plus::looks_like_pngtuber_plus(bytes) {
        return Ok((Source::PngtuberPlus, pngtuber_plus::import(bytes, name)?));
    }
    if rahituber::looks_like_rahituber(bytes) {
        // A layer set sent alone: the pictures are missing, which the importer reports by name.
        return Ok((
            Source::Rahituber,
            rahituber::import(bytes, &HashMap::new(), name)?,
        ));
    }
    Err(ImportError::NotRecognised)
}

fn import_zip(bytes: &[u8], name: &str) -> Result<(Source, Imported), ImportError> {
    // Our own file is a zip too; try it first so its own checks and messages apply.
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| ImportError::NotRecognised)?;
    if zip
        .by_name(fluxtuber_format::archive::MANIFEST_NAME)
        .is_ok()
    {
        let archive = AvatarArchive::read(bytes)?;
        return Ok((
            Source::Fluxtuber,
            Imported {
                archive,
                warnings: Vec::new(),
            },
        ));
    }
    if ora::looks_like_ora(&mut zip) {
        return Ok((Source::Openraster, ora::import(&mut zip, name)?));
    }
    if kra::looks_like_kra(&mut zip) {
        return Ok((Source::Krita, kra::import(&mut zip, name)?));
    }
    let (files, shown_names) = unpack(&mut zip)?;
    let stem = |key: &String| {
        let file = shown_names.get(key).unwrap_or(key);
        file.rsplit_once('.')
            .map_or(file.as_str(), |(s, _)| s)
            .to_owned()
    };
    if let Some(found) = plus_in_zip(&files, &stem, name)? {
        return Ok(found);
    }
    let mut remixes = files.keys().filter(|k| k.ends_with(".pngremix"));
    let mut layer_sets = files.keys().filter(|k| k.ends_with(".xml"));
    match (
        remixes.next(),
        layer_sets.next(),
        remixes.next(),
        layer_sets.next(),
    ) {
        (Some(file), None, None, None) => {
            let own = stem(file);
            Ok((
                Source::Remix,
                remix::import(&files[file], pick_name(name, &own))?,
            ))
        }
        (None, Some(file), None, None) => {
            let own = stem(file);
            let imported = rahituber::import(&files[file], &files, pick_name(name, &own))?;
            Ok((Source::Rahituber, imported))
        }
        (None, None, ..) => Err(ImportError::NotRecognised),
        _ => Err(ImportError::SeveralAvatars),
    }
}

/// A PNGTuber Plus save packed alone in a zip, with Plus's settings file beside it when there
/// is one: the save's blink and jump then follow the settings.
fn plus_in_zip(
    files: &HashMap<String, Vec<u8>>,
    stem: &dyn Fn(&String) -> String,
    name: &str,
) -> Result<Option<(Source, Imported)>, ImportError> {
    let mut saves = files
        .keys()
        .filter(|k| k.ends_with(".save") && pngtuber_plus::looks_like_pngtuber_plus(&files[*k]));
    let (Some(file), None) = (saves.next(), saves.next()) else {
        return Ok(None);
    };
    let own = stem(file);
    let mut imported = pngtuber_plus::import(&files[file], pick_name(name, &own))?;
    if let Some(settings) = files
        .iter()
        .find(|(k, _)| k.rsplit('/').next() == Some("settings.pngtp"))
        .map(|(_, v)| v)
    {
        pngtuber_plus::apply_settings(&mut imported.archive, settings);
        imported.archive.manifest.validate()?;
    }
    Ok(Some((Source::PngtuberPlus, imported)))
}

fn pick_name<'a>(given: &'a str, from_file: &'a str) -> &'a str {
    if given.trim().is_empty() {
        from_file
    } else {
        given
    }
}

/// Files by lower-case name, and each lower-case name's original spelling.
type Unpacked = (HashMap<String, Vec<u8>>, HashMap<String, String>);

/// Every file in the zip by lower-case file name, with the same size limits as `.fluxtuber`.
fn unpack(zip: &mut ZipArchive<Cursor<&[u8]>>) -> Result<Unpacked, ImportError> {
    if zip.len() > MAX_ENTRIES {
        return Err(ImportError::TooLarge(format!(
            "more than {MAX_ENTRIES} files"
        )));
    }
    let mut files = HashMap::new();
    let mut shown_names = HashMap::new();
    let mut total = 0usize;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|_| ImportError::NotRecognised)?;
        if entry.is_dir() {
            continue;
        }
        let Ok(path) = entry.name() else { continue };
        let key = rahituber::picture_key(&path);
        let shown = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
        let mut data = Vec::new();
        let limit = MAX_IMAGE_BYTES.max(MAX_ARCHIVE_BYTES) as u64;
        entry
            .take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|_| ImportError::NotRecognised)?;
        if data.len() as u64 > limit {
            return Err(ImportError::TooLarge(format!("{key} is too big")));
        }
        total += data.len();
        if total > MAX_TOTAL_BYTES {
            return Err(ImportError::TooLarge(format!(
                "unpacks to more than {MAX_TOTAL_BYTES} bytes"
            )));
        }
        shown_names.insert(key.clone(), shown);
        files.insert(key, data);
    }
    Ok((files, shown_names))
}
