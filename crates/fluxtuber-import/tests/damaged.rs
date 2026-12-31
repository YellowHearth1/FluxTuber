//! Damaged and cut-off avatar files: whatever arrives, an import ends with an avatar or an
//! error, never a crash. Each test file is cut short at many places and has bytes changed at
//! random (from a fixed seed, so a failure repeats). `FT_DAMAGED_ROUNDS` runs more rounds, and
//! `FT_DAMAGED_FILES` adds files.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

#[allow(dead_code)]
mod common;
use common::fixtures;

/// xorshift64*: enough randomness to pick bytes, the same on every run.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn files() -> Vec<(String, Vec<u8>)> {
    let format =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fluxtuber-format/tests/fixtures");
    let mut paths: Vec<PathBuf> = [
        "plus_basic.save",
        "remix_basic.pngRemix",
        "remix_lips.pngRemix",
        "remix_old.pngRemix",
        "remix_older.pngRemix",
        "remix_tail.pngRemix",
    ]
    .iter()
    .map(|n| fixtures().join(n))
    .collect();
    paths.extend(["frames_basic.fluxtuber", "rig_voice.fluxtuber"].map(|n| format.join(n)));
    let mut out: Vec<(String, Vec<u8>)> = paths
        .into_iter()
        .map(|p| {
            let name = p.file_name().expect("name").to_string_lossy().into_owned();
            (name, std::fs::read(&p).expect("fixture"))
        })
        .collect();
    out.push(("rahi_basic.zip".into(), rahi_zip()));
    // More files to damage that are not kept here, such as other programs' own demo avatars:
    // `FT_DAMAGED_FILES=a.pngRemix:b.save`.
    if let Ok(more) = std::env::var("FT_DAMAGED_FILES") {
        for path in more.split(':').filter(|p| !p.is_empty()) {
            let name = PathBuf::from(path)
                .file_name()
                .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
            out.push((
                name,
                std::fs::read(path).expect("a file named in FT_DAMAGED_FILES"),
            ));
        }
    }
    out
}

/// The RahiTuber test folder as one zip, the way the studio sends several picked files.
fn rahi_zip() -> Vec<u8> {
    let dir = fixtures().join("rahi_basic");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let entries = names
        .into_iter()
        .map(|n| {
            let bytes = std::fs::read(dir.join(&n)).expect("read");
            (n, bytes)
        })
        .collect();
    zipped(entries)
}

fn zipped(entries: Vec<(String, Vec<u8>)>) -> Vec<u8> {
    use std::io::Write as _;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .expect("start");
        zip.write_all(&bytes).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

/// The files inside a zip, or `None` for anything else.
fn unzipped(bytes: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    use std::io::Read as _;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).ok()?;
        let mut data = Vec::new();
        file.read_to_end(&mut data).ok()?;
        out.push((file.name().ok()?.into_owned(), data));
    }
    Some(out)
}

/// Changes one to eight bytes at random places.
fn damage(bytes: &mut [u8], dice: &mut Dice) {
    if bytes.is_empty() {
        return;
    }
    for _ in 0..1 + dice.below(8) {
        let at = dice.below(bytes.len());
        bytes[at] = dice.next() as u8;
    }
}

fn survives(name: &str, what: &str, bytes: &[u8]) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _ = fluxtuber_import::import_any(bytes, "damaged");
    }));
    assert!(result.is_ok(), "{name}, {what}: the import crashed");
}

#[test]
fn a_damaged_or_cut_off_file_never_crashes_the_import() {
    let rounds: usize = std::env::var("FT_DAMAGED_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(60);
    let mut dice = Dice(0x5eed_f1a7_0b0e_u64 ^ 0x9e37_79b9_7f4a_7c15);
    // Keep the panics' own messages out of the test's output.
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for (name, original) in files() {
        for cut in (1..original.len()).step_by((original.len() / 40).max(1)) {
            survives(&name, &format!("cut at {cut}"), &original[..cut]);
        }
        for round in 0..rounds {
            let mut bytes = original.clone();
            damage(&mut bytes, &mut dice);
            survives(&name, &format!("round {round}"), &bytes);
        }
        // Inside a zip a changed byte would only fail the checksum: damage one file in it, or
        // cut it short, and zip it up again.
        if let Some(entries) = unzipped(&original) {
            for round in 0..rounds {
                let mut entries = entries.clone();
                let pick = dice.below(entries.len());
                let file = &mut entries[pick].1;
                if dice.below(4) == 0 {
                    let keep = dice.below(file.len());
                    file.truncate(keep);
                } else {
                    damage(file, &mut dice);
                }
                let what = format!("{} damaged inside, round {round}", entries[pick].0);
                survives(&name, &what, &zipped(entries));
            }
        }
    }
    std::panic::set_hook(quiet);
}
