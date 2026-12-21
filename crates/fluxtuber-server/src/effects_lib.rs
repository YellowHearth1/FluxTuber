//! The streamer's own effects: `.fluxtuber-effect` files in the `effects/` folder of the data
//! folder, next to the eight built-ins compiled into the program (docs/effects/SPEC.md §6.2).
//!
//! Only the manifests stay in memory; pictures and sounds are read from the file when an
//! overlay asks for them, and overlays keep them by revision.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fluxtuber_format::effect::{
    self, EffectFile, EffectFileError, EffectManifest, MediaKind, WeightReport,
    container::FILE_EXTENSION, revision, roll, weigh,
};
use fluxtuber_redeems::EffectId;
use serde_json::{Value, json};
use tracing::warn;

use crate::hub::Play;
use crate::library::LibraryError;

/// Deleted effects stay in `effects/.trash/` this long, so a mistake can be undone by hand.
const TRASH_KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const TRASH_DIR: &str = ".trash";

/// An effect in the folder.
#[derive(Debug, Clone)]
struct Stored {
    manifest: Arc<EffectManifest>,
    rev: String,
    /// How heavy the effect is for OBS, weighed once when the file is read or saved.
    weight: Arc<WeightReport>,
}

/// Why an effect request was refused.
#[derive(Debug, thiserror::Error)]
pub enum EffectsError {
    #[error("there is no such effect")]
    NotFound,
    #[error("built-in effects can not be changed or deleted")]
    Builtin,
    #[error("rules still use this effect")]
    InUse(Vec<String>),
    #[error(transparent)]
    File(#[from] EffectFileError),
    #[error(transparent)]
    Disk(#[from] LibraryError),
}

/// The effects folder and what is in it.
#[derive(Debug)]
pub struct EffectLibrary {
    dir: PathBuf,
    items: RwLock<BTreeMap<String, Stored>>,
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_owned(),
        source,
    }
}

impl EffectLibrary {
    /// Opens (and creates) the folder. Files that can not be read are skipped with a warning,
    /// so one broken download never stops the server.
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        std::fs::create_dir_all(dir).map_err(io_err(dir))?;
        purge_trash(&dir.join(TRASH_DIR));
        let mut items = BTreeMap::new();
        for entry in std::fs::read_dir(dir).map_err(io_err(dir))?.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(FILE_EXTENSION) {
                continue;
            }
            match read_stored(&path) {
                Ok((id, stored)) => {
                    items.insert(id, stored);
                }
                Err(e) => warn!("skipping effect file {}: {e}", path.display()),
            }
        }
        Ok(Self {
            dir: dir.to_owned(),
            items: RwLock::new(items),
        })
    }

    fn read(&self) -> RwLockReadGuard<'_, BTreeMap<String, Stored>> {
        self.items.read().unwrap_or_else(|p| p.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, BTreeMap<String, Stored>> {
        self.items.write().unwrap_or_else(|p| p.into_inner())
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.{FILE_EXTENSION}"))
    }

    /// Whether an effect with this id exists, built-in or in the folder.
    pub fn knows(&self, id: &str) -> bool {
        effect::builtin(id).is_some() || self.read().contains_key(id)
    }

    /// Every effect, built-ins first, for lists in the control page and the window.
    pub fn list(&self) -> Vec<Value> {
        let mut out: Vec<Value> = effect::builtins()
            .iter()
            .map(|e| summary(e, &builtin_rev(e), true, &weigh(e, &BTreeMap::new())))
            .collect();
        out.extend(
            self.read()
                .values()
                .map(|s| summary(&s.manifest, &s.rev, false, &s.weight)),
        );
        out
    }

    fn with_manifest<R>(&self, id: &str, f: impl FnOnce(&EffectManifest) -> R) -> Option<R> {
        if let Some(e) = effect::builtin(id) {
            return Some(f(e));
        }
        self.read().get(id).map(|s| f(&s.manifest))
    }

    /// Decides one play of an effect: a fresh seed, the values of its knobs from `chosen`,
    /// and which thrown things hit. `force` makes every throw hit (`true`) or miss (`false`),
    /// for trying an effect out.
    pub fn prepare(
        &self,
        effect: &EffectId,
        viewer: &str,
        chosen: &BTreeMap<String, serde_json::Number>,
        force: Option<bool>,
    ) -> Play {
        let seed = random_seed();
        let (params, hits, costume_ms) = self
            .with_manifest(effect.as_str(), |m| {
                let params = roll::params_for(m, chosen);
                let mut hits = roll::roll_hits(m, &params, seed);
                if let Some(hit) = force {
                    for rolled in hits.values_mut() {
                        rolled.fill(hit);
                    }
                }
                let costume_ms = roll::costume_ms(m, &params, &hits);
                (params, hits, costume_ms)
            })
            .unwrap_or_default();
        Play {
            effect: effect.clone(),
            viewer: viewer.to_owned(),
            seed,
            hits,
            params,
            input: String::new(),
            costume: None,
            costume_ms,
        }
    }

    /// `effect.json` of an effect, as the overlay plays it, and its revision.
    pub fn manifest(&self, id: &str) -> Option<(Value, String)> {
        if let Some(e) = effect::builtin(id) {
            return Some((e.json.clone(), builtin_rev(e)));
        }
        self.read()
            .get(id)
            .map(|s| (s.manifest.json.clone(), s.rev.clone()))
    }

    /// One picture or sound of an effect in the folder.
    pub fn media(&self, id: &str, path: &str) -> Result<(MediaKind, Vec<u8>), EffectsError> {
        if !self.read().contains_key(id) {
            return Err(EffectsError::NotFound);
        }
        let file = self.load(id)?;
        let bytes = file.media.get(path).ok_or(EffectsError::NotFound)?;
        let kind = MediaKind::of(path, bytes).ok_or(EffectsError::NotFound)?;
        Ok((kind, bytes.clone()))
    }

    fn load(&self, id: &str) -> Result<EffectFile, EffectsError> {
        let path = self.path_of(id);
        let bytes = std::fs::read(&path).map_err(io_err(&path))?;
        Ok(EffectFile::read(&bytes)?)
    }

    /// Adds an effect file. An id that is taken gets a number (`tomato-2`); returns the id
    /// it was saved under.
    pub fn import(&self, bytes: &[u8]) -> Result<String, EffectsError> {
        let mut file = EffectFile::read(bytes)?;
        let mut items = self.write();
        let id = free_id(&file.manifest.id, |id| {
            effect::builtin(id).is_some() || items.contains_key(id)
        });
        if id != file.manifest.id {
            file = file.with_id(&id)?;
        }
        let stored = self.save(&file)?;
        items.insert(id.clone(), stored);
        Ok(id)
    }

    /// Replaces an effect in the folder with a new version of itself.
    pub fn replace(&self, id: &str, bytes: &[u8]) -> Result<(), EffectsError> {
        if effect::builtin(id).is_some() {
            return Err(EffectsError::Builtin);
        }
        let mut file = EffectFile::read(bytes)?;
        if file.manifest.id != id {
            file = file.with_id(id)?;
        }
        let stored = self.save(&file)?;
        self.write().insert(id.to_owned(), stored);
        Ok(())
    }

    fn save(&self, file: &EffectFile) -> Result<Stored, EffectsError> {
        let bytes = file.write()?;
        let path = self.path_of(&file.manifest.id);
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &bytes).map_err(io_err(&tmp))?;
        std::fs::rename(&tmp, &path).map_err(io_err(&path))?;
        Ok(Stored {
            manifest: Arc::new(file.manifest.clone()),
            rev: revision(&bytes),
            weight: Arc::new(weigh(&file.manifest, &file.media)),
        })
    }

    /// Moves an effect to the trash. `used_by` are the ids of rules that play it; while there
    /// are any, the effect stays.
    pub fn delete(&self, id: &str, used_by: Vec<String>) -> Result<(), EffectsError> {
        if effect::builtin(id).is_some() {
            return Err(EffectsError::Builtin);
        }
        if !used_by.is_empty() {
            return Err(EffectsError::InUse(used_by));
        }
        let mut items = self.write();
        if !items.contains_key(id) {
            return Err(EffectsError::NotFound);
        }
        let trash = self.dir.join(TRASH_DIR);
        std::fs::create_dir_all(&trash).map_err(io_err(&trash))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let from = self.path_of(id);
        let to = trash.join(format!("{id}-{stamp}.{FILE_EXTENSION}"));
        std::fs::rename(&from, &to).map_err(io_err(&from))?;
        items.remove(id);
        Ok(())
    }

    /// The whole file of an effect, for saving or sending to a friend. Built-ins come as a
    /// file with only `effect.json`, since their pictures are drawn by the overlay.
    pub fn export(&self, id: &str) -> Result<Vec<u8>, EffectsError> {
        if let Some(e) = effect::builtin(id) {
            let manifest_bytes = serde_json::to_vec_pretty(&e.json)
                .map_err(|err| LibraryError::Invalid(err.to_string()))?;
            let file = EffectFile {
                manifest: e.clone(),
                manifest_bytes,
                media: BTreeMap::new(),
            };
            return Ok(file.write()?);
        }
        if !self.read().contains_key(id) {
            return Err(EffectsError::NotFound);
        }
        let path = self.path_of(id);
        Ok(std::fs::read(&path).map_err(io_err(&path))?)
    }
}

fn read_stored(path: &Path) -> Result<(String, Stored), EffectsError> {
    let bytes = std::fs::read(path).map_err(io_err(path))?;
    let file = EffectFile::read(&bytes)?;
    let id = file.manifest.id.clone();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    // The file name is the id; a renamed copy or a built-in's id would clash.
    if stem != id || effect::builtin(&id).is_some() {
        return Err(LibraryError::Invalid(format!(
            "the file must be named after its effect id {id:?}, which must not be a built-in"
        ))
        .into());
    }
    Ok((
        id,
        Stored {
            weight: Arc::new(weigh(&file.manifest, &file.media)),
            manifest: Arc::new(file.manifest),
            rev: revision(&bytes),
        },
    ))
}

/// A seed for one play. Every `RandomState` gets fresh random keys from the system, so this
/// needs no random number crate; the seed only spreads hits and pieces, it guards nothing.
fn random_seed() -> u32 {
    use std::hash::BuildHasher as _;
    let hash = std::collections::hash_map::RandomState::new().hash_one(SystemTime::now());
    (hash ^ (hash >> 32)) as u32
}

fn builtin_rev(e: &EffectManifest) -> String {
    revision(e.json.to_string().as_bytes())
}

fn summary(e: &EffectManifest, rev: &str, builtin: bool, weight: &WeightReport) -> Value {
    json!({
        "id": e.id,
        "name": e.name,
        "icon": e.json.get("icon").cloned().unwrap_or(Value::Null),
        "builtin": builtin,
        "rev": rev,
        "params": e.params,
        "costume": fluxtuber_format::effect::roll::has_costume(e),
        "weight": weight,
    })
}

/// `id`, or `id-2`, `id-3`… whichever is free, still within the 64 characters an id may have.
fn free_id(id: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(id) {
        return id.to_owned();
    }
    (2u32..)
        .map(|n| {
            let suffix = format!("-{n}");
            let keep = id.len().min(64 - suffix.len());
            format!("{}{suffix}", &id[..keep])
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| id.to_owned())
}

/// Removes trash older than [`TRASH_KEEP`]. Problems are only logged.
fn purge_trash(trash: &Path) {
    let Ok(entries) = std::fs::read_dir(trash) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > TRASH_KEEP);
        if old && let Err(e) = std::fs::remove_file(entry.path()) {
            warn!("could not empty the effects trash: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ids_count_up_and_stay_short() {
        let taken = ["tomato", "tomato-2"];
        assert_eq!(free_id("bonk", |id| taken.contains(&id)), "bonk");
        assert_eq!(free_id("tomato", |id| taken.contains(&id)), "tomato-3");
        let long = "a".repeat(64);
        let next = free_id(&long, |id| id == long);
        assert_eq!(next.len(), 64);
        assert!(next.ends_with("-2"));
    }
}
