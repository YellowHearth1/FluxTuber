//! A copy of the streamer's settings in one file and back (`fluxtuber_format::backup`):
//! `GET /api/backup` gives the file, and `fluxtuber restore FILE` puts it into the data folder
//! while FluxTuber is stopped. Passwords and keys (`secrets.json`, `fluxer-secrets.json`) are
//! never read or written here.

use std::path::Path;

use fluxtuber_format::backup::{FOLDERS, SETTINGS_FILES, allowed};

/// The files of the data folder that belong in a backup, by their path in it.
pub fn collect(dir: &Path) -> std::io::Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for name in SETTINGS_FILES {
        match std::fs::read(dir.join(name)) {
            Ok(bytes) => files.push((name.to_owned(), bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    for (folder, _) in FOLDERS {
        let entries = match std::fs::read_dir(dir.join(folder)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .map(|name| format!("{folder}/{name}"))
            .filter(|path| allowed(path))
            .collect();
        names.sort();
        for path in names {
            files.push((path.clone(), std::fs::read(dir.join(&path))?));
        }
    }
    Ok(files)
}

/// Writes the files of a backup into the data folder, each one whole or not at all. Files that
/// are there and not in the backup stay; files in both are replaced. Answers how many were
/// written.
pub fn restore(dir: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<usize> {
    let mut written = 0;
    for (path, bytes) in files {
        // `read` already left out every other name; checked again because this writes files.
        if !allowed(path) {
            continue;
        }
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = target.with_extension("restoring");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &target)?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_stray_files_stay_out_and_a_restore_brings_the_rest_back() {
        let from = tempfile::tempdir().expect("dir");
        let d = from.path();
        std::fs::write(d.join("roster.json"), b"{\"r\":1}").expect("write");
        std::fs::write(d.join("secrets.json"), b"token").expect("write");
        std::fs::write(d.join("fluxer-secrets.json"), b"token").expect("write");
        std::fs::create_dir_all(d.join("avatars")).expect("dir");
        std::fs::write(d.join("avatars/fox.fluxtuber"), b"fox").expect("write");
        std::fs::write(d.join("avatars/fox.tmp"), b"half").expect("write");
        let files = collect(d).expect("collected");
        let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["roster.json", "avatars/fox.fluxtuber"]);

        let to = tempfile::tempdir().expect("dir");
        std::fs::write(to.path().join("secrets.json"), b"mine").expect("write");
        assert_eq!(restore(to.path(), &files).expect("restored"), 2);
        assert_eq!(
            std::fs::read(to.path().join("avatars/fox.fluxtuber")).expect("read"),
            b"fox"
        );
        assert_eq!(
            std::fs::read(to.path().join("secrets.json")).expect("read"),
            b"mine",
            "own keys stay"
        );
    }
}
