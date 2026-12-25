use super::*;

const HOUR: u64 = 3600;

fn olya() -> Profile {
    Profile {
        person: "1@fluxer.app".into(),
        username: "olya".into(),
        global_name: Some("Оля".into()),
        avatar: None,
    }
}

fn petro() -> Profile {
    Profile {
        person: "2@fluxer.app".into(),
        username: "petro".into(),
        global_name: None,
        avatar: Some("abc".into()),
    }
}

fn room_with(token: &str, uses: Option<u32>, auto: bool) -> Room {
    let mut room = Room::default();
    room.add_invite(
        token,
        NewInvite {
            id: "i1".into(),
            label: "  Для Петра  ".into(),
            uses,
            lasts: Some(24 * HOUR),
            auto_approve: auto,
        },
        0,
    )
    .expect("invite");
    room
}

#[test]
fn an_invite_keeps_only_the_hash_and_its_label_trimmed() {
    let room = room_with("secret-token", Some(1), false);
    let invite = &room.invites[0];
    assert_eq!(invite.label, "Для Петра");
    assert_ne!(invite.token_hash, "secret-token");
    assert_eq!(invite.token_hash.len(), 64);
    let json = serde_json::to_string(&room).expect("json");
    assert!(
        !json.contains("secret-token"),
        "the token never reaches the file"
    );
}

#[test]
fn a_sign_in_waits_for_the_host_and_uses_up_the_invite() {
    let mut room = room_with("t", Some(1), false);
    assert!(room.check_invite("t", 10).is_ok());
    assert_eq!(room.check_invite("wrong", 10).err(), Some(Refused::Unknown));
    assert_eq!(room.sign_in("t", olya(), 10), Ok(Standing::Waiting));
    assert_eq!(room.standing("1@fluxer.app"), Standing::Waiting);
    // Signing in again while waiting does not use another sign-in.
    assert_eq!(room.sign_in("t", olya(), 11), Ok(Standing::Waiting));
    assert_eq!(room.sign_in("t", petro(), 12), Err(Refused::UsedUp));
    room.approve("1@fluxer.app", 20).expect("let in");
    assert_eq!(room.standing("1@fluxer.app"), Standing::Member);
    assert_eq!(
        room.member("1@fluxer.app").expect("in").profile.name(),
        "Оля"
    );
    assert_eq!(room.profile("2@fluxer.app"), None);
}

#[test]
fn invites_expire_and_can_be_taken_back() {
    let mut room = room_with("t", None, true);
    assert_eq!(room.sign_in("t", petro(), 24 * HOUR), Err(Refused::Expired));
    assert!(room.revoke_invite("i1"));
    assert_eq!(room.check_invite("t", 0).err(), Some(Refused::Unknown));
    assert!(!room.revoke_invite("nope"));
    // A closed invite stays on the host's list for a week, then goes.
    room.expire(24 * HOUR + 6 * 24 * HOUR);
    assert_eq!(room.invites.len(), 1);
    room.expire(24 * HOUR + 8 * 24 * HOUR);
    assert!(room.invites.is_empty());
}

#[test]
fn an_invite_that_lets_people_in_needs_no_host() {
    let mut room = room_with("t", None, true);
    assert_eq!(room.sign_in("t", olya(), 1), Ok(Standing::Member));
    assert_eq!(room.sign_in("t", petro(), 2), Ok(Standing::Member));
    assert_eq!(room.invites[0].used, 2);
    room.settings.max_members = 2;
    let third = Profile {
        person: "3@fluxer.app".into(),
        ..petro()
    };
    assert_eq!(room.sign_in("t", third, 3), Err(Refused::Full));
}

#[test]
fn banned_people_stay_out_whatever_they_bring() {
    let mut room = room_with("t", None, true);
    assert_eq!(room.sign_in("t", olya(), 1), Ok(Standing::Member));
    room.add_session("s1", "1@fluxer.app", 1);
    room.ban("1@fluxer.app", "Оля", 2);
    assert_eq!(room.standing("1@fluxer.app"), Standing::Banned);
    assert_eq!(room.session("s1", 3), None, "their sessions ended");
    assert_eq!(room.sign_in("t", olya(), 4), Err(Refused::Banned));
    assert_eq!(room.invites[0].used, 1, "a banned sign-in uses nothing");
    room.ban("1@fluxer.app", "Оля", 5);
    assert_eq!(room.bans.len(), 1, "banned once");
    assert!(room.unban("1@fluxer.app"));
    assert_eq!(room.sign_in("t", olya(), 6), Ok(Standing::Member));
}

#[test]
fn sessions_last_while_used_and_end_with_the_member() {
    let mut room = room_with("t", None, true);
    room.sign_in("t", olya(), 0).expect("in");
    room.add_session("s1", "1@fluxer.app", 0);
    assert_eq!(
        room.session("s1", SESSION_SECS - 1).as_deref(),
        Some("1@fluxer.app")
    );
    // Using it made it last again from then.
    assert!(room.session("s1", 2 * SESSION_SECS - 2).is_some());
    assert!(
        room.session("s1", 4 * SESSION_SECS).is_none(),
        "unused too long"
    );
    room.add_session("s2", "1@fluxer.app", 0);
    assert!(room.kick("1@fluxer.app"));
    assert!(room.session("s2", 1).is_none());
    // A person keeps only a few sessions; the oldest goes.
    for i in 0..=MAX_SESSIONS {
        room.add_session(&format!("x{i}"), "2@fluxer.app", i as u64);
    }
    assert_eq!(room.sessions.len(), MAX_SESSIONS);
    assert!(room.session("x0", 10).is_none());
    room.end_session("x1");
    assert!(room.session("x1", 10).is_none());
}

#[test]
fn waiting_has_a_limit_and_an_end() {
    let mut room = room_with("t", None, false);
    for i in 0..MAX_WAITING {
        let p = Profile {
            person: format!("{i}@fluxer.app"),
            ..petro()
        };
        assert_eq!(room.sign_in("t", p, 0), Ok(Standing::Waiting));
    }
    let late = Profile {
        person: "99@fluxer.app".into(),
        ..petro()
    };
    assert_eq!(
        room.sign_in("t", late.clone(), 0),
        Err(Refused::TooManyWaiting)
    );
    assert!(room.deny("0@fluxer.app"));
    room.expire(WAIT_SECS);
    assert!(room.requests.is_empty(), "a day later nobody waits");
    let mut room = room_with("t", None, false);
    room.sign_in("t", late, 0).expect("waits");
    room.leave("99@fluxer.app");
    assert_eq!(room.standing("99@fluxer.app"), Standing::Outside);
}

#[test]
fn an_old_room_file_reads_with_defaults() {
    let room: Room = serde_json::from_str("{}").expect("empty file");
    assert!(
        room.settings.review_avatars,
        "the host checks avatars unless they say otherwise"
    );
    assert_eq!(room.settings.max_members, 25);
}

#[test]
fn a_session_moves_its_end_at_most_once_an_hour() {
    let mut room = room_with("t", None, true);
    room.sign_in("t", petro(), 0).expect("in");
    room.add_session("s1", "2@fluxer.app", 0);
    assert_eq!(
        room.use_session("s1", 10),
        (Some("2@fluxer.app".into()), false)
    );
    assert_eq!(
        room.use_session("s1", TOUCH_SECS),
        (Some("2@fluxer.app".into()), true)
    );
    assert_eq!(
        room.use_session("s1", TOUCH_SECS + 5),
        (Some("2@fluxer.app".into()), false)
    );
}
