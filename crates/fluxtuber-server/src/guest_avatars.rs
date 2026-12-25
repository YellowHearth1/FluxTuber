//! Avatars guests send through the public door (docs/instance-voice/DESIGN.md §5.5). A file
//! is checked and written again by FluxTuber before anything keeps it; while it waits for the
//! host it sits in `room-pending/`, outside the library, so nothing shows it on stream.

use std::path::PathBuf;

use fluxtuber_format::AvatarArchive;
use fluxtuber_room::Review;
use fluxtuber_room::sha256::sha256_hex;

use crate::http::AppState;
use crate::library::LibraryError;
use crate::room::now;

/// Largest avatar file a guest may send: smaller than the host's own limit, since anyone with
/// an invite can send one.
pub const MAX_GUEST_AVATAR_BYTES: usize = 16 * 1024 * 1024;

/// A short, file-safe name for a person: the start of the hash of `id@host`.
fn key(person: &str) -> String {
    sha256_hex(person.as_bytes())[..16].to_owned()
}

/// The library id of a guest's avatar.
pub fn avatar_id(person: &str) -> String {
    format!("guest-{}", key(person))
}

fn pending_path(person: &str, dir: &std::path::Path) -> PathBuf {
    dir.join("room-pending")
        .join(format!("{}.fluxtuber", key(person)))
}

/// How the person is written on the stream list: short for the home instance.
fn roster_id(state: &AppState, person: &str) -> Option<String> {
    state.fluxer.stored_id(person)
}

/// Checks a sent file and makes FluxTuber's own copy of it: the pictures are read and the
/// file written again, so nothing else that was in it is kept.
pub async fn check(bytes: Vec<u8>) -> Result<(Vec<u8>, String), LibraryError> {
    tokio::task::spawn_blocking(move || {
        let mut archive = AvatarArchive::read(&bytes)?;
        fluxtuber_import::trim_rig(&mut archive);
        let name = archive.manifest.name.clone();
        Ok::<_, LibraryError>((archive.write()?, name))
    })
    .await
    .map_err(|e| LibraryError::Invalid(format!("check stopped: {e}")))?
}

/// A member sent a checked file: it waits for the host, or shows at once.
pub async fn receive(
    state: &AppState,
    person: &str,
    bytes: Vec<u8>,
    name: &str,
) -> Result<Review, LibraryError> {
    let sha = sha256_hex(&bytes);
    let review = state
        .room
        .change(|room| room.send_avatar(person, &sha, name, now()))?
        .ok_or_else(|| LibraryError::Invalid("not_a_member".into()))?;
    let dir = state.library.read().await.dir().to_owned();
    let pending = pending_path(person, &dir);
    match review {
        Review::Pending => {
            if let Some(folder) = pending.parent() {
                std::fs::create_dir_all(folder).map_err(|source| LibraryError::Io {
                    path: folder.to_owned(),
                    source,
                })?;
            }
            crate::library::write_atomically(&pending, &bytes)?;
        }
        _ => {
            let _ = std::fs::remove_file(&pending);
            show(state, person, &bytes).await?;
        }
    }
    let shown = state
        .room
        .read(|room| room.profile(person).map(|p| p.name().to_owned()))
        .unwrap_or_default();
    state.room.log("avatar", person, &shown);
    state.hub.room_changed();
    Ok(review)
}

/// Puts the guest on the stream list wearing `bytes`.
async fn show(state: &AppState, person: &str, bytes: &[u8]) -> Result<(), LibraryError> {
    let id = roster_id(state, person).ok_or_else(|| LibraryError::Invalid("bad_person".into()))?;
    let name = state
        .room
        .read(|room| room.profile(person).map(|p| p.name().to_owned()))
        .unwrap_or_else(|| id.clone());
    let mut library = state.library.write().await;
    let avatar = avatar_id(person);
    library.store_as(&avatar, bytes)?;
    library.wear_guest_avatar(&id, &name, &avatar)?;
    drop(library);
    state.hub.roster_changed();
    Ok(())
}

/// The waiting file, for the host to look at.
pub async fn pending(state: &AppState, person: &str) -> Option<AvatarArchive> {
    let dir = state.library.read().await.dir().to_owned();
    let bytes = std::fs::read(pending_path(person, &dir)).ok()?;
    AvatarArchive::read(&bytes).ok()
}

/// The host decided about a waiting avatar. False when nothing waited.
pub async fn decide(state: &AppState, person: &str, shown: bool) -> Result<bool, LibraryError> {
    let dir = state.library.read().await.dir().to_owned();
    let path = pending_path(person, &dir);
    let Ok(bytes) = std::fs::read(&path) else {
        return Ok(false);
    };
    if !state
        .room
        .change(|room| room.decide_avatar(person, shown))?
    {
        return Ok(false);
    }
    if shown {
        show(state, person, &bytes).await?;
    }
    let _ = std::fs::remove_file(&path);
    Ok(true)
}

/// The person left or was sent away: they come off the stream list with their avatar, and a
/// waiting file goes.
pub async fn forget(state: &AppState, person: &str) {
    let dir = state.library.read().await.dir().to_owned();
    let _ = std::fs::remove_file(pending_path(person, &dir));
    let Some(id) = roster_id(state, person) else {
        return;
    };
    let result = state
        .library
        .write()
        .await
        .forget_guest(&id, &avatar_id(person));
    match result {
        Ok(()) => state.hub.roster_changed(),
        Err(e) => tracing::warn!("could not take a guest off the list: {e}"),
    }
}
