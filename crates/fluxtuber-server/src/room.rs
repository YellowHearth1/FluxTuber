//! The host's room on disk (docs/instance-voice/DESIGN.md §5): `room.json` (owner-only, mode
//! 600) holds invites, people waiting, members, bans and sign-ins, only ever as token hashes;
//! `room-log.jsonl` records who came and went, without tokens.
//!
//! The rules live in `fluxtuber-room`; this keeps them on disk and passes the time in.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use fluxtuber_room::Room;
use serde::Serialize;

use crate::library::LibraryError;
use crate::store::{read_json, write_json};

/// The log is started again once it grows past this many bytes; the old one is kept beside it.
const LOG_BYTES: u64 = 1024 * 1024;

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The room and where it is kept.
#[derive(Debug)]
pub struct RoomStore {
    path: PathBuf,
    log: PathBuf,
    room: Mutex<Room>,
}

/// One line of the join log.
#[derive(Serialize)]
struct LogLine<'a> {
    at: u64,
    what: &'a str,
    person: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    name: &'a str,
}

impl RoomStore {
    /// Reads `room.json` from the data folder, or starts an empty room.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let path = dir.join("room.json");
        let room: Room = read_json(&path)?;
        Ok(Self {
            log: dir.join("room-log.jsonl"),
            path,
            room: Mutex::new(room),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Room> {
        self.room.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Looks at the room without changing it.
    pub fn read<T>(&self, look: impl FnOnce(&Room) -> T) -> T {
        look(&self.lock())
    }

    /// Changes the room and saves it, also when the change was refused, since a refused
    /// sign-in may still have dropped what had run out.
    pub fn change<T>(&self, change: impl FnOnce(&mut Room) -> T) -> Result<T, LibraryError> {
        let mut room = self.lock();
        let out = change(&mut room);
        write_json(&self.path, &*room, true)?;
        Ok(out)
    }

    /// Changes the room, and saves it only when the change says it changed something.
    pub fn change_if<T>(
        &self,
        change: impl FnOnce(&mut Room) -> (T, bool),
    ) -> Result<T, LibraryError> {
        let mut room = self.lock();
        let (out, changed) = change(&mut room);
        if changed {
            write_json(&self.path, &*room, true)?;
        }
        Ok(out)
    }

    /// Adds a line to the join log. A log that can not be written is not worth failing for.
    pub fn log(&self, what: &str, person: &str, name: &str) {
        let line = LogLine {
            at: now(),
            what,
            person,
            name,
        };
        let Ok(mut text) = serde_json::to_string(&line) else {
            return;
        };
        text.push('\n');
        if std::fs::metadata(&self.log).is_ok_and(|m| m.len() > LOG_BYTES) {
            let _ = std::fs::rename(&self.log, self.log.with_extension("jsonl.1"));
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log);
        if let Ok(mut file) = file {
            let _ = file.write_all(text.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_survives_a_restart_and_logs_without_tokens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = RoomStore::open(dir.path()).expect("open");
        store
            .change(|room| {
                room.add_invite(
                    "tok",
                    fluxtuber_room::NewInvite {
                        id: "i1".into(),
                        label: "A".into(),
                        uses: Some(1),
                        ..Default::default()
                    },
                    now(),
                )
                .map(|_| ())
            })
            .expect("saved")
            .expect("made");
        store.log("invite", "", "A");
        let again = RoomStore::open(dir.path()).expect("reopen");
        assert_eq!(again.read(|r| r.invites.len()), 1);
        let file = std::fs::read_to_string(dir.path().join("room.json")).expect("file");
        assert!(!file.contains("\"tok\""));
        let log = std::fs::read_to_string(dir.path().join("room-log.jsonl")).expect("log");
        assert!(log.contains("\"what\":\"invite\""), "{log}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.path().join("room.json"))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "only the owner can read it");
        }
    }
}
