//! Open and moderated rooms (REQUIREMENTS R24, docs/instance-voice/DESIGN.md §5.1): with
//! `--access open` or `--access moderated` the public door gets a lasting page, `/join`, that
//! anyone can open to sign in with Fluxer. Behind it is one invite with no limit and no end,
//! [`DOOR_INVITE`]: in an open room people who sign in through it come straight in, in a
//! moderated one they wait for the host. Its token is new each time the server starts, and the
//! last one goes, so a private room has no such invite at all.

use crate::config::AccessMode;
use crate::http::AppState;
use crate::room::RoomStore;
use fluxtuber_room::NewInvite;

/// The id of the lasting invite behind `/join`.
pub const DOOR_INVITE: &str = "door";

/// Takes back the invite of the last run and, in an open or moderated room, makes a new one.
/// Returns the new invite's token.
pub fn set_up(room: &RoomStore, access: AccessMode, now: u64) -> Result<Option<String>, String> {
    let token = match access {
        AccessMode::Private => None,
        AccessMode::Open | AccessMode::Moderated => {
            Some(crate::store::random_token(32).map_err(|e| format!("no random numbers: {e}"))?)
        }
    };
    room.change(|room| {
        // Gone, not only taken back, so the host's list does not grow by a line each start.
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
                        auto_approve: access == AccessMode::Open,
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

/// Opens the door of an open or moderated room for this run; nothing in a private one.
pub fn start(state: &AppState) -> Result<(), String> {
    let token = set_up(&state.room, state.access, crate::room::now())?;
    if token.is_some() {
        let mode = match state.access {
            AccessMode::Open => "open: people who sign in come straight in",
            _ => "moderated: people who sign in wait for you",
        };
        tracing::info!("the room is {mode}; its page is /join on the public door");
        if state.access == AccessMode::Open && !state.room.read(|r| r.settings.review_avatars) {
            tracing::warn!(
                "in an open room anyone's avatar goes on stream unchecked: turn on \"New guest avatars wait for my check\" on the Room page"
            );
        }
    }
    state.public.set_door(token);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_room::{Profile, Standing};

    fn profile(person: &str) -> Profile {
        Profile {
            person: person.into(),
            username: "u".into(),
            global_name: None,
            avatar: None,
        }
    }

    #[test]
    fn each_start_makes_a_new_door_and_closes_the_old_one() {
        let dir = tempfile::tempdir().expect("dir");
        let room = RoomStore::open(dir.path()).expect("room");
        let first = set_up(&room, AccessMode::Moderated, 10)
            .expect("set up")
            .expect("token");
        let second = set_up(&room, AccessMode::Open, 20)
            .expect("set up")
            .expect("token");
        assert_ne!(first, second);
        room.change(|r| {
            assert_eq!(
                r.sign_in(&first, profile("1@h"), 30),
                Err(fluxtuber_room::Refused::Unknown),
                "the old page's token no longer works"
            );
            assert_eq!(
                r.sign_in(&second, profile("1@h"), 30),
                Ok(Standing::Member),
                "an open room lets people straight in"
            );
        })
        .expect("save");
        assert_eq!(
            set_up(&room, AccessMode::Private, 40).expect("set up"),
            None
        );
        room.read(|r| {
            assert!(
                r.check_invite(&second, 50).is_err(),
                "a private room has no door"
            );
        });
    }

    #[test]
    fn people_wait_in_a_moderated_room() {
        let dir = tempfile::tempdir().expect("dir");
        let room = RoomStore::open(dir.path()).expect("room");
        let token = set_up(&room, AccessMode::Moderated, 10)
            .expect("set up")
            .expect("token");
        let standing = room
            .change(|r| r.sign_in(&token, profile("2@h"), 20))
            .expect("save");
        assert_eq!(standing, Ok(Standing::Waiting));
    }
}
