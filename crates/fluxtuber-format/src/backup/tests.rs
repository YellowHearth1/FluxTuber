use super::*;

fn files() -> Vec<(String, Vec<u8>)> {
    vec![
        ("roster.json".into(), br#"{"participants":[]}"#.to_vec()),
        ("avatars/fox.fluxtuber".into(), vec![1, 2, 3]),
        ("effects/wave.fluxtuber-effect".into(), vec![4, 5]),
    ]
}

#[test]
fn only_settings_avatars_and_effects_belong_in_a_backup() {
    for ok in [
        "roster.json",
        "redeems.json",
        "fluxer.json",
        "avatars/fox-2.fluxtuber",
        "effects/wave.fluxtuber-effect",
    ] {
        assert!(allowed(ok), "{ok}");
    }
    for no in [
        "secrets.json",
        "fluxer-secrets.json",
        "avatars/../secrets.json",
        "avatars/a/b.fluxtuber",
        "avatars/.fluxtuber",
        "avatars/fox.png",
        "effects/x.fluxtuber",
        "/roster.json",
        "avatars\\fox.fluxtuber",
        "other/fox.fluxtuber",
    ] {
        assert!(!allowed(no), "{no}");
    }
}

#[test]
fn a_backup_reads_back_what_was_written() {
    let bytes = write(&files()).expect("written");
    let (back, skipped) = read(&bytes).expect("read");
    assert_eq!(back, files());
    assert_eq!(skipped, 0);
}

#[test]
fn secrets_are_never_written_and_never_read_back() {
    let mut with_secret = files();
    with_secret.push(("secrets.json".into(), b"token".to_vec()));
    assert!(matches!(
        write(&with_secret),
        Err(BackupError::Forbidden(_))
    ));

    // A file made by hand with a secret and a path out of the folder: both are left out.
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.start_file(MARKER_NAME, options).expect("marker");
    zip.write_all(br#"{"format":"fluxtuber-backup","format_version":1}"#)
        .expect("marker");
    for name in ["secrets.json", "avatars/../../x.fluxtuber", "roster.json"] {
        zip.start_file(name, options).expect("entry");
        zip.write_all(b"{}").expect("entry");
    }
    let bytes = zip.finish().expect("zip").into_inner();
    let (back, skipped) = read(&bytes).expect("read");
    assert_eq!(back, vec![("roster.json".to_owned(), b"{}".to_vec())]);
    assert_eq!(skipped, 2);
}

#[test]
fn other_files_and_newer_backups_are_refused() {
    assert!(matches!(
        read(b"not a zip"),
        Err(BackupError::NotABackup(_))
    ));
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(MARKER_NAME, SimpleFileOptions::default())
        .expect("marker");
    zip.write_all(br#"{"format":"fluxtuber-backup","format_version":9}"#)
        .expect("marker");
    let bytes = zip.finish().expect("zip").into_inner();
    assert!(matches!(read(&bytes), Err(BackupError::Newer(9))));
}
