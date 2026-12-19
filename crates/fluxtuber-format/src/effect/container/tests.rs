use std::io::{Cursor, Write};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;

const RAIN: &str = include_str!("../../../../../docs/effects/examples/gif-tomato-rain.json");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest of a picture";
const GIF: &[u8] = b"GIF89a rest of a picture";
const OGG: &[u8] = b"OggS rest of a sound";

/// Entries of a test zip: name and bytes.
type Entries<'a> = &'a [(&'a str, &'a [u8])];

fn zip_of(entries: Entries<'_>) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(data).expect("data");
    }
    zip.finish().expect("zip").into_inner()
}

fn rain() -> Vec<u8> {
    zip_of(&[
        ("effect.json", RAIN.as_bytes()),
        ("images/tomato.gif", GIF),
        ("images/splat.png", PNG),
        ("sounds/splat.ogg", OGG),
    ])
}

#[test]
fn reads_writes_and_reads_again() {
    let file = EffectFile::read(&rain()).expect("read");
    assert_eq!(file.manifest.id, "gif-tomato-rain");
    assert_eq!(file.media.len(), 3);
    let bytes = file.write().expect("write");
    assert_eq!(
        file.write().expect("write again"),
        bytes,
        "same bytes every time"
    );
    let again = EffectFile::read(&bytes).expect("read again");
    assert_eq!(again, file);
}

#[test]
fn missing_media_is_named() {
    let bytes = zip_of(&[
        ("effect.json", RAIN.as_bytes()),
        ("images/tomato.gif", GIF),
        ("sounds/splat.ogg", OGG),
    ]);
    let err = EffectFile::read(&bytes).expect_err("refused");
    assert_eq!(
        err,
        EffectFileError::MissingMedia("images/splat.png".into())
    );
    assert_eq!(err.code(), "missing_media");
}

#[test]
fn refuses_hostile_or_wrong_entries() {
    let cases: [(Entries<'_>, &str); 6] = [
        (
            &[("effect.json", RAIN.as_bytes()), ("../evil.png", PNG)],
            "forbidden_entry",
        ),
        (
            &[
                ("effect.json", RAIN.as_bytes()),
                ("images/.hidden.png", PNG),
            ],
            "forbidden_entry",
        ),
        (
            &[("effect.json", RAIN.as_bytes()), ("script.js", b"alert(1)")],
            "forbidden_entry",
        ),
        // A sound in the pictures folder and an SVG are not media.
        (
            &[("effect.json", RAIN.as_bytes()), ("images/tomato.gif", OGG)],
            "unsupported_media",
        ),
        (
            &[
                ("effect.json", RAIN.as_bytes()),
                ("images/a.svg", b"<svg/>"),
            ],
            "unsupported_media",
        ),
        (&[("images/tomato.gif", GIF)], "missing_manifest"),
    ];
    for (entries, code) in cases {
        let err = EffectFile::read(&zip_of(entries)).expect_err("refused");
        let names: Vec<&str> = entries.iter().map(|(n, _)| *n).collect();
        assert_eq!(err.code(), code, "{names:?}: {err}");
    }
    assert_eq!(
        EffectFile::read(b"not a zip").expect_err("refused").code(),
        "not_an_archive"
    );
}

#[test]
fn sizes_count_what_is_unpacked() {
    let big = vec![0xFFu8; MAX_SOUND_BYTES + 1];
    let bytes = zip_of(&[("effect.json", RAIN.as_bytes()), ("sounds/splat.ogg", &big)]);
    assert_eq!(
        EffectFile::read(&bytes).expect_err("refused").code(),
        "too_large"
    );
}

#[test]
fn bad_and_newer_manifests_get_their_codes() {
    let newer = RAIN.replace("\"format_version\": 1", "\"format_version\": 9");
    let bytes = zip_of(&[("effect.json", newer.as_bytes())]);
    assert_eq!(
        EffectFile::read(&bytes).expect_err("refused").code(),
        "newer_version"
    );
    let bytes = zip_of(&[("effect.json", b"{\"format\": \"fluxtuber-effect\"}")]);
    assert_eq!(
        EffectFile::read(&bytes).expect_err("refused").code(),
        "bad_manifest"
    );
}

#[test]
fn renaming_keeps_everything_else() {
    let file = EffectFile::read(&rain()).expect("read");
    let copy = file.with_id("gif-tomato-rain-2").expect("rename");
    assert_eq!(copy.manifest.id, "gif-tomato-rain-2");
    assert_eq!(copy.media, file.media);
    assert_eq!(copy.manifest.json["layers"], file.manifest.json["layers"]);
    assert!(copy.with_id("Bad Id").is_err(), "ids are still checked");
}

#[test]
fn sounds_are_sniffed() {
    assert_eq!(SoundKind::sniff(b"OggS...."), Some(SoundKind::Ogg));
    assert_eq!(SoundKind::sniff(b"ID3\x04..."), Some(SoundKind::Mp3));
    assert_eq!(SoundKind::sniff(&[0xFF, 0xFB, 0x90]), Some(SoundKind::Mp3));
    assert_eq!(
        SoundKind::sniff(b"RIFF\0\0\0\0WAVEfmt "),
        Some(SoundKind::Wav)
    );
    assert_eq!(SoundKind::sniff(b"RIFF\0\0\0\0WEBPVP8 "), None);
    assert_eq!(SoundKind::sniff(b"fLaC"), None);
}

#[test]
fn revision_follows_the_bytes() {
    assert_eq!(revision(b""), "cbf29ce484222325");
    assert_eq!(revision(b"a"), "af63dc4c8601ec8c");
    assert_ne!(
        revision(&rain()),
        revision(
            &EffectFile::read(&rain())
                .expect("read")
                .write()
                .expect("write")[1..]
        )
    );
}
