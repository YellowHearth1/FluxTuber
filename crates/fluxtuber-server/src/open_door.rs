//! Open and moderated rooms (REQUIREMENTS R24, docs/instance-voice/DESIGN.md §5.1): the public
//! door can have a lasting page, `/join`, that anyone can open to sign in with Fluxer. Behind
//! it is one invite with no limit and no end, [`DOOR_INVITE`]: in an open room people who sign
//! in through it come straight in, in a moderated one they wait for the host.
//!
//! The host turns the page on in the Room settings (`settings.door`), or with
//! `--access open | moderated`, which wins over the saved choice. Its token is new each time
//! the page opens, and the last one goes, so a closed page leaves no invite behind.

use crate::config::AccessMode;
use crate::http::AppState;
use crate::room::RoomStore;
use fluxtuber_room::{DoorMode, NewInvite};

/// The id of the lasting invite behind `/join`.
pub const DOOR_INVITE: &str = "door";

/// The page the room gets: what `--access` says, otherwise the host's saved choice.
pub fn mode_for(access: AccessMode, saved: DoorMode) -> DoorMode {
    match access {
        AccessMode::Private => saved,
        AccessMode::Moderated => DoorMode::Moderated,
        AccessMode::Open => DoorMode::Open,
    }
}

/// Takes back the page's last invite and, unless `mode` is off, makes a new one. Returns the
/// new invite's token. The host's saved choice is not touched: `--access` must not change it.
pub fn set_up(room: &RoomStore, mode: DoorMode, now: u64) -> Result<Option<String>, String> {
    let token = match mode {
        DoorMode::Off => None,
        DoorMode::Moderated | DoorMode::Open => {
            Some(crate::store::random_token(32).map_err(|e| format!("no random numbers: {e}"))?)
        }
    };
    room.change(|room| {
        // Gone, not only taken back, so the host's list does not grow by a line each time.
        room.invites.retain(|i| i.id != DOOR_INVITE);
        match &token {
            Some(token) => room
                .add_invite(
                    token,
                    NewInvite {
                        id: DOOR_INVITE.into(),
                        label: String::new(),
                        uses: None,
                        lasts: None,
                        auto_approve: mode == DoorMode::Open,
                    },
                    now,
                )
                .map(|_| ()),
            None => Ok(()),
        }
    })
    .map_err(|e| format!("cannot save the room: {e}"))??;
    Ok(token)
}

/// Opens or closes the page for this run. Without the public door there is no page, whatever
/// was saved, and the saved choice is kept for when the door is back.
pub fn apply(state: &AppState, mode: DoorMode) -> Result<(), String> {
    if state.public.listening.is_none() {
        state.public.set_door(None);
        return Ok(());
    }
    let token = set_up(&state.room, mode, crate::room::now())?;
    if token.is_some() {
        let what = match mode {
            DoorMode::Open => "open: people who sign in come straight in",
            _ => "moderated: people who sign in wait for you",
        };
        tracing::info!("the room is {what}; its page is /join on the public door");
        if mode == DoorMode::Open && !state.room.read(|r| r.settings.review_avatars) {
            tracing::warn!(
                "in an open room anyone's avatar goes on stream unchecked: turn on \"New guest avatars wait for my check\" on the Room page"
            );
        }
    }
    state.public.set_door(token);
    Ok(())
}

/// The page at start: `--access`, or what the host chose on the Room page last time.
pub fn start(state: &AppState) -> Result<(), String> {
    let saved = state.room.read(|r| r.settings.door);
    apply(state, mode_for(state.access, saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_room::{Profile, Refused, Standing};

    fn profile(person: &str) -> Profile {
        Profile {
            person: person.into(),
            username: "u".into(),
            global_name: None,
            avatar: None,
        }
    }

    #[test]
    fn the_command_line_wins_over_the_saved_choice() {
        assert_eq!(
            mode_for(AccessMode::Private, DoorMode::Open),
            DoorMode::Open
        );
        assert_eq!(mode_for(AccessMode::Private, DoorMode::Off), DoorMode::Off);
        assert_eq!(
            mode_for(AccessMode::Moderated, DoorMode::Open),
            DoorMode::Moderated
        );
        assert_eq!(mode_for(AccessMode::Open, DoorMode::Off), DoorMode::Open);
    }

    #[test]
    fn each_opening_makes_a_new_door_and_closes_the_old_one() {
        let dir = tempfile::tempdir().expect("dir");
        let room = RoomStore::open(dir.path()).expect("room");
        let first = set_up(&room, DoorMode::Moderated, 10)
            .expect("set up")
            .expect("token");
        let second = set_up(&room, DoorMode::Open, 20)
            .expect("set up")
            .expect("token");
        assert_ne!(first, second);
        room.change(|r| {
            assert_eq!(
                r.sign_in(&first, profile("1@h"), 30),
                Err(Refused::Unknown),
                "the old page's token no longer works"
            );
            assert_eq!(
                r.sign_in(&second, profile("1@h"), 30),
                Ok(Standing::Member),
                "an open room lets people straight in"
            );
        })
        .expect("save");
        assert_eq!(set_up(&room, DoorMode::Off, 40).expect("set up"), None);
        room.read(|r| {
            assert!(
                r.check_invite(&second, 50).is_err(),
                "a closed page lets nobody in"
            );
            assert!(r.invites.iter().all(|i| i.id != DOOR_INVITE));
        });
    }

    #[test]
    fn people_wait_in_a_moderated_room() {
        let dir = tempfile::tempdir().expect("dir");
        let room = RoomStore::open(dir.path()).expect("room");
        let token = set_up(&room, DoorMode::Moderated, 10)
            .expect("set up")
            .expect("token");
        let standing = room
            .change(|r| r.sign_in(&token, profile("2@h"), 20))
            .expect("save");
        assert_eq!(standing, Ok(Standing::Waiting));
    }
}
