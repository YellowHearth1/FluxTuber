//! Avatars on disk and the list of participants (the roster).
//!
//! Layout of the data folder:
//!
//! ```text
//! avatars/<id>.fluxtuber   one file per avatar
//! roster.json              who appears on stream, with which avatar
//! ```
//!
//! Two example avatars are built into the program so a beginner sees something working before
//! drawing anything.

use crate::hub::VoiceFrom;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fluxtuber_format::{Anchors, AvatarArchive, AvatarBody, ChromaKey, Manifest, Visibility};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::warn;

mod guests;
mod wardrobe;
pub use wardrobe::{MAX_WARDROBE, next_avatar};

/// Example avatar drawn with whole frames.
const EXAMPLE_FRAMES: &[u8] =
    include_bytes!("../../fluxtuber-format/tests/fixtures/frames_basic.fluxtuber");
/// Example avatar built from parts.
const EXAMPLE_RIG: &[u8] =
    include_bytes!("../../fluxtuber-format/tests/fixtures/rig_basic.fluxtuber");

/// Ids of the built-in avatars. They start with `example-` so they never clash with uploads,
/// which get ids made by [`make_avatar_id`] and can not start with that prefix.
pub const EXAMPLE_FRAMES_ID: &str = "example-frames";
/// See [`EXAMPLE_FRAMES_ID`].
pub const EXAMPLE_RIG_ID: &str = "example-rig";

/// Most participants on one roster. Far more than fit on a stream; the limit only protects the
/// overlay from an accidental huge file.
pub const MAX_PARTICIPANTS: usize = 200;

/// Things that can go wrong with the library.
#[derive(Debug, Error)]
pub enum LibraryError {
    /// The avatar file is broken.
    #[error(transparent)]
    Format(#[from] fluxtuber_format::FormatError),
    /// A disk operation failed.
    #[error("disk error at {path}: {source}")]
    Io {
        /// Path involved.
        path: PathBuf,
        /// Underlying error.
        source: std::io::Error,
    },
    /// `roster.json` could not be read.
    #[error("roster.json is damaged: {0}")]
    BadRoster(String),
    /// A request named something that does not exist or is not allowed.
    #[error("{0}")]
    Invalid(String),
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_owned(),
        source,
    }
}

/// One person shown on stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Participant {
    /// Fluxer user ID, a decimal number as text.
    pub fluxer_user_id: String,
    /// Name shown in the control page.
    pub display_name: String,
    /// Id of the avatar in the library.
    pub avatar: String,
    /// Shown on stream or hidden.
    #[serde(default = "yes")]
    pub visible: bool,
    /// The person's own avatars to switch between, in turn (see [`next_avatar`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wardrobe: Vec<String>,
    /// Where their talking comes from (DESIGN.md §3); left out for the usual choice.
    #[serde(default, skip_serializing_if = "VoiceFrom::is_auto")]
    pub voice: VoiceFrom,
}

fn yes() -> bool {
    true
}

/// Short description of an avatar for lists.
#[derive(Debug, Clone, Serialize)]
pub struct AvatarSummary {
    /// Library id.
    pub id: String,
    /// Name from the manifest.
    pub name: String,
    /// `frames` or `rig`.
    pub kind: &'static str,
    /// Built into the program.
    pub builtin: bool,
    /// Background removal, if switched on.
    pub chroma_key: Option<ChromaKey>,
    /// Canvas size in pixels, so the program can offer to shrink a very big avatar.
    pub canvas: fluxtuber_format::manifest::Canvas,
    /// Picture to preview settings on: the idle frame, or the first always-visible part.
    pub preview: Option<String>,
    /// Names of the avatar's own costumes, for per-person costume choices.
    pub costumes: Vec<String>,
    /// The avatar's expressions, to switch them from the program.
    pub expressions: Vec<LookName>,
    /// The avatar's toggles, with how each starts.
    pub toggles: Vec<ToggleName>,
}

/// An expression as the program lists it.
#[derive(Debug, Clone, Serialize)]
pub struct LookName {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A toggle as the program lists it.
#[derive(Debug, Clone, Serialize)]
pub struct ToggleName {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub on: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

/// Picks the picture the control page shows when the avatar's settings are changed.
fn preview_picture(manifest: &Manifest) -> Option<String> {
    match &manifest.avatar {
        AvatarBody::Frames(f) => Some(f.idle.clone()),
        AvatarBody::Rig(rig) => {
            let always = |v: Visibility| v == Visibility::Any;
            let mut parts: Vec<_> = rig.parts.iter().filter(|p| p.image.is_some()).collect();
            parts.sort_by_key(|p| (!(always(p.mouth) && always(p.eyes)), p.z));
            parts.first().and_then(|p| p.image.clone())
        }
    }
}

/// Avatars and roster, loaded in memory.
#[derive(Debug)]
pub struct Library {
    dir: PathBuf,
    avatars: BTreeMap<String, Arc<AvatarArchive>>,
    roster: Vec<Participant>,
}

/// Checks a Fluxer user ID in its stored form: a snowflake (`123`, someone on the home
/// instance) or `123@chat.example.org` (someone on another instance). See
/// [`fluxtuber_fluxer::identity`].
pub fn valid_fluxer_id(id: &str) -> bool {
    fluxtuber_fluxer::identity::is_stored_form(id)
}

/// Makes a file-safe id from an avatar name: ASCII letters and digits only, plus a number when
/// needed to stay unique. Cyrillic names give `avatar`, `avatar-2`, ...
pub fn make_avatar_id(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    base.truncate(40);
    if base.is_empty() || base.starts_with("example") {
        base = format!("avatar{}", if base.is_empty() { "" } else { "-own" });
    }
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

impl Library {
    /// Loads the data folder, creating it when missing. A broken avatar file is skipped with a
    /// warning so one bad file cannot stop the stream.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let avatars_dir = dir.join("avatars");
        std::fs::create_dir_all(&avatars_dir).map_err(io_err(&avatars_dir))?;
        let mut avatars = BTreeMap::new();
        avatars.insert(
            EXAMPLE_FRAMES_ID.to_owned(),
            Arc::new(AvatarArchive::read(EXAMPLE_FRAMES)?),
        );
        avatars.insert(
            EXAMPLE_RIG_ID.to_owned(),
            Arc::new(AvatarArchive::read(EXAMPLE_RIG)?),
        );
        for entry in std::fs::read_dir(&avatars_dir).map_err(io_err(&avatars_dir))? {
            let path = entry.map_err(io_err(&avatars_dir))?.path();
            let Some(id) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".fluxtuber"))
                .map(str::to_owned)
            else {
                continue;
            };
            if id.starts_with("example-") {
                continue;
            }
            match std::fs::read(&path)
                .map_err(io_err(&path))
                .and_then(|b| Ok(AvatarArchive::read(&b)?))
            {
                Ok(archive) => {
                    avatars.insert(id, Arc::new(archive));
                }
                Err(e) => warn!("skipping avatar {}: {e}", path.display()),
            }
        }
        let roster_path = dir.join("roster.json");
        let roster = match std::fs::read(&roster_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| LibraryError::BadRoster(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(io_err(&roster_path)(e)),
        };
        Ok(Self {
            dir: dir.to_owned(),
            avatars,
            roster,
        })
    }

    /// All avatars, built-in first.
    pub fn avatars(&self) -> Vec<AvatarSummary> {
        let mut list: Vec<_> = self
            .avatars
            .iter()
            .map(|(id, a)| AvatarSummary {
                id: id.clone(),
                name: a.manifest.name.clone(),
                kind: match a.manifest.avatar {
                    AvatarBody::Frames(_) => "frames",
                    AvatarBody::Rig(_) => "rig",
                },
                builtin: id.starts_with("example-"),
                chroma_key: a.manifest.chroma_key.clone(),
                canvas: a.manifest.canvas,
                preview: preview_picture(&a.manifest),
                costumes: a.manifest.costumes.iter().map(|c| c.name.clone()).collect(),
                expressions: a
                    .manifest
                    .expressions
                    .iter()
                    .map(|e| LookName {
                        name: e.name.clone(),
                        label: e.label.clone(),
                    })
                    .collect(),
                toggles: a
                    .manifest
                    .toggles
                    .iter()
                    .map(|t| ToggleName {
                        name: t.name.clone(),
                        label: t.label.clone(),
                        on: t.on,
                        group: t.group.clone(),
                    })
                    .collect(),
            })
            .collect();
        list.sort_by_key(|a| !a.builtin);
        list
    }

    /// The data folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// One avatar by id.
    pub fn avatar(&self, id: &str) -> Option<Arc<AvatarArchive>> {
        self.avatars.get(id).cloned()
    }

    /// Checks, stores and returns the id of an uploaded `.fluxtuber` file.
    pub fn add_avatar(&mut self, bytes: &[u8]) -> Result<String, LibraryError> {
        let archive = AvatarArchive::read(bytes)?;
        self.store(archive, bytes)
    }

    /// Adds an avatar made by the program itself, for example by an import.
    pub fn add_archive(&mut self, archive: AvatarArchive) -> Result<String, LibraryError> {
        let bytes = archive.write()?;
        self.store(archive, &bytes)
    }

    /// The stored file of an avatar, written again from what was read.
    pub fn export(&self, id: &str) -> Result<Vec<u8>, LibraryError> {
        let archive = self
            .avatars
            .get(id)
            .ok_or_else(|| LibraryError::Invalid(format!("unknown avatar {id:?}")))?;
        Ok(archive.write()?)
    }

    /// Puts a changed copy of a stored avatar in its place, under the same id. Built-in
    /// avatars stay as they are.
    pub fn replace(&mut self, id: &str, bytes: &[u8]) -> Result<(), LibraryError> {
        if id.starts_with("example-") {
            return Err(LibraryError::Invalid(
                "built-in avatars can not be changed".into(),
            ));
        }
        if !self.avatars.contains_key(id) {
            return Err(LibraryError::Invalid(format!("unknown avatar {id:?}")));
        }
        let archive = AvatarArchive::read(bytes)?;
        let path = self.dir.join("avatars").join(format!("{id}.fluxtuber"));
        write_atomically(&path, bytes)?;
        self.avatars.insert(id.to_owned(), Arc::new(archive));
        Ok(())
    }

    /// Takes a stored avatar out of the library and deletes its file. Built-in avatars stay,
    /// and so does an avatar someone on the list wears: they would have nothing to show.
    pub fn remove_avatar(&mut self, id: &str) -> Result<(), LibraryError> {
        if id.starts_with("example-") {
            return Err(LibraryError::Invalid(
                "built-in avatars can not be deleted".into(),
            ));
        }
        if !self.avatars.contains_key(id) {
            return Err(LibraryError::Invalid(format!("unknown avatar {id:?}")));
        }
        if let Some(p) = self.roster.iter().find(|p| p.avatar == id) {
            return Err(LibraryError::Invalid(format!(
                "{} on the list wears this avatar",
                p.display_name
            )));
        }
        let path = self.dir.join("avatars").join(format!("{id}.fluxtuber"));
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(&path)(e)),
        }
        self.avatars.remove(id);
        // Nobody keeps a deleted avatar to switch to.
        let mut changed = false;
        for p in &mut self.roster {
            let before = p.wardrobe.len();
            p.wardrobe.retain(|a| a != id);
            changed |= p.wardrobe.len() != before;
        }
        if changed {
            self.save_roster()?;
        }
        Ok(())
    }

    /// Switches background removal on with the given settings, or off with `None`. Built-in
    /// avatars stay as they are.
    pub fn set_chroma_key(&mut self, id: &str, key: Option<ChromaKey>) -> Result<(), LibraryError> {
        self.change_manifest(id, |m| m.chroma_key = key)
    }

    /// Sets or clears where effects aim on an avatar (`anchors`).
    pub fn set_anchors(&mut self, id: &str, anchors: Option<Anchors>) -> Result<(), LibraryError> {
        self.change_manifest(id, |m| m.anchors = anchors.filter(|a| !a.is_empty()))
    }

    /// Changes one stored avatar's manifest, checks it and writes the file again. Built-in
    /// avatars stay as they are.
    fn change_manifest(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Manifest),
    ) -> Result<(), LibraryError> {
        if id.starts_with("example-") {
            return Err(LibraryError::Invalid(
                "built-in avatars can not be changed".into(),
            ));
        }
        let current = self
            .avatars
            .get(id)
            .ok_or_else(|| LibraryError::Invalid(format!("unknown avatar {id:?}")))?;
        let mut archive = AvatarArchive::clone(current);
        change(&mut archive.manifest);
        archive.manifest.validate()?;
        let bytes = archive.write()?;
        let path = self.dir.join("avatars").join(format!("{id}.fluxtuber"));
        write_atomically(&path, &bytes)?;
        self.avatars.insert(id.to_owned(), Arc::new(archive));
        Ok(())
    }

    fn store(&mut self, archive: AvatarArchive, bytes: &[u8]) -> Result<String, LibraryError> {
        let id = make_avatar_id(&archive.manifest.name, |id| self.avatars.contains_key(id));
        let path = self.dir.join("avatars").join(format!("{id}.fluxtuber"));
        write_atomically(&path, bytes)?;
        self.avatars.insert(id.clone(), Arc::new(archive));
        Ok(id)
    }

    /// Each person's choice of where their talking comes from, for [`crate::hub::Hub::set_voice_rules`].
    pub fn voice_rules(&self) -> Vec<(String, VoiceFrom)> {
        self.roster
            .iter()
            .map(|p| (p.fluxer_user_id.clone(), p.voice))
            .collect()
    }

    /// Everyone on the roster.
    pub fn roster(&self) -> &[Participant] {
        &self.roster
    }

    /// Adds a participant or changes an existing one, then saves the roster.
    pub fn upsert_participant(&mut self, p: Participant) -> Result<(), LibraryError> {
        if !valid_fluxer_id(&p.fluxer_user_id) {
            return Err(LibraryError::Invalid("not a Fluxer ID".into()));
        }
        if !self.avatars.contains_key(&p.avatar) {
            return Err(LibraryError::Invalid(format!(
                "unknown avatar {:?}",
                p.avatar
            )));
        }
        wardrobe::check(&p.wardrobe, &self.avatars)?;
        let name = p.display_name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return Err(LibraryError::Invalid(
                "name must be 1 to 64 characters".into(),
            ));
        }
        let p = Participant {
            display_name: name.to_owned(),
            ..p
        };
        let full = self.roster.len() >= MAX_PARTICIPANTS;
        match self
            .roster
            .iter_mut()
            .find(|x| x.fluxer_user_id == p.fluxer_user_id)
        {
            Some(existing) => *existing = p,
            None if full => {
                return Err(LibraryError::Invalid(format!(
                    "at most {MAX_PARTICIPANTS} participants"
                )));
            }
            None => self.roster.push(p),
        }
        self.save_roster()
    }

    /// Removes a participant. Returns `false` when there was nobody with that ID.
    pub fn remove_participant(&mut self, fluxer_user_id: &str) -> Result<bool, LibraryError> {
        let before = self.roster.len();
        self.roster.retain(|p| p.fluxer_user_id != fluxer_user_id);
        if self.roster.len() == before {
            return Ok(false);
        }
        self.save_roster()?;
        Ok(true)
    }

    /// Rewrites every ID on the roster after the home instance moved, so each entry still means
    /// the same person. Saves only when something changed.
    pub fn rehome(&mut self, old_host: &str, new_host: &str) -> Result<(), LibraryError> {
        let mut changed = false;
        for p in &mut self.roster {
            let id = fluxtuber_fluxer::identity::rehome(&p.fluxer_user_id, old_host, new_host);
            if id != p.fluxer_user_id {
                p.fluxer_user_id = id;
                changed = true;
            }
        }
        // Two entries can become one person when an ID on the new home was also stored in
        // full; the first keeps its place.
        let mut seen = std::collections::HashSet::new();
        let before = self.roster.len();
        self.roster
            .retain(|p| seen.insert(p.fluxer_user_id.clone()));
        if changed || self.roster.len() != before {
            self.save_roster()?;
        }
        Ok(())
    }

    fn save_roster(&self) -> Result<(), LibraryError> {
        let bytes = serde_json::to_vec_pretty(&self.roster)
            .map_err(|e| LibraryError::BadRoster(e.to_string()))?;
        write_atomically(&self.dir.join("roster.json"), &bytes)
    }
}

/// Writes to a temporary file next to the target and renames it, so a crash never leaves a
/// half-written roster or avatar behind.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), LibraryError> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(io_err(&tmp))?;
    std::fs::rename(&tmp, path).map_err(io_err(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avatar_ids_are_safe_and_unique() {
        let none = |_: &str| false;
        assert_eq!(make_avatar_id("Котик", none), "avatar");
        assert_eq!(make_avatar_id("My Cool Cat!", none), "my-cool-cat");
        assert_eq!(make_avatar_id("../../etc", none), "etc");
        assert_eq!(make_avatar_id("example-frames", none), "avatar-own");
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
        };
        assert!(lib.upsert_participant(p.clone()).is_err());
        let p = Participant {
            fluxer_user_id: "1".into(),
            avatar: "nope".into(),
            ..p
        };
        assert!(lib.upsert_participant(p).is_err());
    }
}
