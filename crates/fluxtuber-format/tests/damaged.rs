//! Damaged and cut-off files that the format reads from other people: avatar files, effect
//! files and backups. Reading them ends with the file or an error, never a crash.
//! `FT_DAMAGED_ROUNDS` runs more rounds.

use std::io::{Cursor, Read as _, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use fluxtuber_format::AvatarArchive;
use fluxtuber_format::effect::EffectFile;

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

    /// Changes one to eight bytes, or now and then cuts the bytes short.
    fn damage(&mut self, bytes: &mut Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if self.below(5) == 0 {
            let keep = self.below(bytes.len());
            bytes.truncate(keep);
            return;
        }
        for _ in 0..1 + self.below(8) {
            let at = self.below(bytes.len());
            bytes[at] = self.next() as u8;
        }
    }
}

fn rounds() -> usize {
    std::env::var("FT_DAMAGED_ROUNDS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(60)
}

fn zipped(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .expect("start");
        zip.write_all(bytes).expect("write");
    }
    zip.finish().expect("finish").into_inner()
}

fn unzipped(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).expect("entry");
            let mut data = Vec::new();
            file.read_to_end(&mut data).expect("read");
            (file.name().expect("name").into_owned(), data)
        })
        .collect()
}

/// Damages `original` as a whole and file by file inside it, and reads each copy with `read`.
fn try_damaged(what: &str, original: &[u8], seed: u64, read: impl Fn(&[u8])) {
    let mut dice = Dice(seed);
    let entries = unzipped(original);
    for round in 0..rounds() {
        let bytes = if dice.below(3) == 0 {
            let mut bytes = original.to_vec();
            dice.damage(&mut bytes);
            bytes
        } else {
            let mut entries = entries.clone();
            let pick = dice.below(entries.len());
            dice.damage(&mut entries[pick].1);
            zipped(&entries)
        };
        let result = catch_unwind(AssertUnwindSafe(|| read(&bytes)));
        assert!(result.is_ok(), "{what}, round {round}: reading crashed");
    }
}

#[test]
fn damaged_avatar_effect_and_backup_files_never_crash_the_reader() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for (i, name) in ["frames_voice.fluxtuber", "rig_voice.fluxtuber"]
        .iter()
        .enumerate()
    {
        let original = std::fs::read(fixtures.join(name)).expect("fixture");
        try_damaged(name, &original, 0x0061_7661 + i as u64, |b| {
            let _ = AvatarArchive::read(b);
        });
    }
    let effect = zipped(&[(
        "effect.json".into(),
        include_bytes!("../../../docs/effects/builtin/tomato.json").to_vec(),
    )]);
    assert!(
        EffectFile::read(&effect).is_ok(),
        "the undamaged effect reads"
    );
    try_damaged("tomato effect", &effect, 0x0065_6666, |b| {
        let _ = EffectFile::read(b);
    });
    let backup = fluxtuber_format::backup::write(&[
        (
            "avatars/a.fluxtuber".into(),
            std::fs::read(fixtures.join("rig_basic.fluxtuber")).expect("fixture"),
        ),
        ("roster.json".into(), br#"{"participants":[]}"#.to_vec()),
    ])
    .expect("backup");
    try_damaged("backup", &backup, 0x0062_6b70, |b| {
        let _ = fluxtuber_format::backup::read(b);
    });
}

#[test]
fn a_picture_header_of_any_bytes_never_crashes_the_size_reader() {
    use fluxtuber_format::effect::picture_size::picture_size;
    let mut dice = Dice(0x0070_6963);
    let starts: [&[u8]; 3] = [b"\x89PNG\r\n\x1a\n", b"GIF89a", b"RIFF\0\0\0\0WEBP"];
    for round in 0..rounds() * 50 {
        let start = starts[round % starts.len()];
        let mut bytes = start.to_vec();
        for _ in 0..dice.below(200) {
            bytes.push(dice.next() as u8);
        }
        // Now and then a real chunk or block name, so the reader goes further in.
        let names: [&[u8]; 6] = [b"IHDR", b"acTL", b"VP8X", b"ANMF", b"\x2c", b"\x21\xf9"];
        if dice.below(2) == 0 && bytes.len() > start.len() + 8 {
            let name = names[dice.below(names.len())];
            let at = start.len() + dice.below(bytes.len() - start.len() - name.len());
            bytes[at..at + name.len()].copy_from_slice(name);
        }
        let result = catch_unwind(AssertUnwindSafe(|| picture_size(&bytes)));
        assert!(
            result.is_ok(),
            "picture round {round}: the size reader crashed"
        );
    }
}
