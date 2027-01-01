//! The library's roster and avatar ids.

use super::*;

#[test]
fn avatar_ids_are_safe_and_unique() {
    let none = |_: &str| false;
    assert_eq!(make_avatar_id("Котик", none), "avatar");
    assert_eq!(make_avatar_id("My Cool Cat!", none), "my-cool-cat");
    assert_eq!(make_avatar_id("../../etc", none), "etc");
    assert_eq!(make_avatar_id("example-frames", none), "avatar-own");
    assert_eq!(make_avatar_id("Con", none), "con-avatar");
    assert_eq!(
        make_avatar_id("cat", |id| id == "cat" || id == "cat-2"),
        "cat-3"
    );
}

#[test]
fn fluxer_ids_are_numbers() {
    assert!(valid_fluxer_id("1234567890123456789"));
    assert!(!valid_fluxer_id(""));
    assert!(!valid_fluxer_id("12a"));
    assert!(!valid_fluxer_id("99999999999999999999"));
    assert!(valid_fluxer_id("42@chat.example.org"));
    assert!(!valid_fluxer_id("42@Chat.Example.org"));
}

#[test]
fn roster_survives_restart() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut lib = Library::open(dir.path()).expect("open");
    assert_eq!(lib.avatars().len(), 2);
    let id = lib.add_avatar(EXAMPLE_RIG).expect("upload");
    lib.upsert_participant(Participant {
        fluxer_user_id: "42".into(),
        display_name: " Друг ".into(),
        avatar: id.clone(),
        visible: true,
        wardrobe: Vec::new(),
        voice: VoiceFrom::Auto,
        voice_delay_ms: 0,
    })
    .expect("add");
    let again = Library::open(dir.path()).expect("reopen");
    assert_eq!(again.roster()[0].display_name, "Друг");
    assert_eq!(again.roster()[0].avatar, id);
    assert!(again.avatar(&id).is_some());
}

#[test]
fn chroma_key_is_saved_and_survives_restart() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut lib = Library::open(dir.path()).expect("open");
    let id = lib.add_avatar(EXAMPLE_FRAMES).expect("add");
    lib.set_chroma_key(&id, Some(ChromaKey::green()))
        .expect("switch on");
    assert!(lib.set_chroma_key(EXAMPLE_RIG_ID, None).is_err());
    assert!(lib.set_chroma_key("nobody", None).is_err());
    let mut broken = ChromaKey::green();
    broken.color = "red".into();
    assert!(lib.set_chroma_key(&id, Some(broken)).is_err());

    let lib = Library::open(dir.path()).expect("reopen");
    let summary = lib
        .avatars()
        .into_iter()
        .find(|a| a.id == id)
        .expect("listed");
    assert_eq!(summary.chroma_key, Some(ChromaKey::green()));
    assert_eq!(summary.preview.as_deref(), Some("images/idle.png"));
}

#[test]
fn rejects_unknown_avatar_and_bad_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut lib = Library::open(dir.path()).expect("open");
    let p = Participant {
        fluxer_user_id: "x".into(),
        display_name: "A".into(),
        avatar: EXAMPLE_RIG_ID.into(),
        visible: true,
        wardrobe: Vec::new(),
        voice: VoiceFrom::Auto,
        voice_delay_ms: 0,
    };
    assert!(lib.upsert_participant(p.clone()).is_err());
    let p = Participant {
        fluxer_user_id: "1".into(),
        avatar: "nope".into(),
        ..p
    };
    assert!(lib.upsert_participant(p).is_err());
}

#[test]
fn a_second_avatar_with_the_same_name_gets_a_number() {
    let none = |_: &str| false;
    assert_eq!(numbered_name("Cat", none), "Cat");
    assert_eq!(numbered_name("Cat", |n| n == "Cat"), "Cat (2)");
    assert_eq!(
        numbered_name("Cat", |n| n == "Cat" || n == "Cat (2)"),
        "Cat (3)"
    );
}

#[test]
fn the_same_avatar_brought_in_twice_can_be_told_apart() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut lib = Library::open(dir.path()).expect("open");
    let first = lib.add_avatar(EXAMPLE_RIG).expect("first");
    let second = lib.add_avatar(EXAMPLE_RIG).expect("second");
    let name = |id: &str| lib.avatar(id).expect("stored").manifest.name.clone();
    assert_ne!(name(&first), name(&second));
    assert!(
        name(&second).ends_with(" (3)"),
        "the example itself holds the plain name"
    );
    let again = Library::open(dir.path()).expect("reopen");
    assert_eq!(
        again.avatar(&second).expect("kept").manifest.name,
        name(&second)
    );
}
