//! A PNGTuber Plus save opened in the window brings Plus's own settings along. Plus keeps its
//! blink, its jump and "bounce on costume change" in `settings.pngtp` in its data folder (Godot's
//! `app_userdata/PNGTuberPlus`), not in the save. When such a file is found beside the save or
//! in that folder, the window sends both in one zip, which the importer reads as a save with its
//! settings.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The settings file's name, as Plus writes it.
const SETTINGS: &str = "settings.pngtp";
/// The folder name Godot gives Plus's data (its project name).
const PLUS_FOLDER: &str = "PNGTuberPlus";
/// A settings file is a few hundred bytes; anything far larger is not one.
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;

/// The bytes to send for `path`: a zip of the save and Plus's settings when `path` is a save
/// and the settings are found, else `bytes` as they are.
pub(super) fn with_settings(path: &Path, bytes: Vec<u8>) -> Vec<u8> {
    let is_save = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("save"));
    if !is_save {
        return bytes;
    }
    let Some(settings) = places(path)
        .into_iter()
        .find_map(|p| super::roster::read_limited(&p, MAX_SETTINGS_BYTES).ok())
    else {
        return bytes;
    };
    zip_of(&bytes, &settings).unwrap_or(bytes)
}

/// Where Plus's settings may be: beside the save first, then Plus's own data folder.
fn places(save: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = save.parent() {
        out.push(dir.join(SETTINGS));
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    if let Some(data) = data {
        out.push(
            data.join("godot/app_userdata")
                .join(PLUS_FOLDER)
                .join(SETTINGS),
        );
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        out.push(
            PathBuf::from(appdata)
                .join("Godot/app_userdata")
                .join(PLUS_FOLDER)
                .join(SETTINGS),
        );
    }
    out
}

fn zip_of(save: &[u8], settings: &[u8]) -> Option<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("avatar.save", opts).ok()?;
    zip.write_all(save).ok()?;
    zip.start_file(SETTINGS, opts).ok()?;
    zip.write_all(settings).ok()?;
    Some(zip.finish().ok()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_takes_the_settings_beside_it() {
        let dir = std::env::temp_dir().join(format!("ft-plus-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let save = dir.join("me.save");
        std::fs::write(&save, b"{}").expect("save");
        std::fs::write(dir.join(SETTINGS), br#"{"bounce": 300}"#).expect("settings");
        let sent = with_settings(&save, b"{}".to_vec());
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(sent)).expect("a zip");
        let names: Vec<String> = zip
            .file_names()
            .map(|n| n.expect("a name").into_owned())
            .collect();
        assert_eq!(names, ["avatar.save", SETTINGS]);
        assert!(zip.by_name(SETTINGS).is_ok());
        // Other files are never wrapped.
        let png = dir.join("me.png");
        assert_eq!(with_settings(&png, b"x".to_vec()), b"x");
        std::fs::remove_file(dir.join(SETTINGS)).ok();
        std::fs::remove_file(&save).ok();
        std::fs::remove_dir(&dir).ok();
    }
}
