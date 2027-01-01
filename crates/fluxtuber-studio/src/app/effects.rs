//! "Ефекти" page: the server's effects, trying them on stream, and adding, exporting and
//! deleting the streamer's own effect files.

use std::path::PathBuf;

use fluxtuber_redeems::EffectId;
use iced::Task;

use super::roster::read_limited;
use super::{App, Message};
use crate::api::{ApiError, Force};
use crate::i18n::t;

/// Largest effect file the window sends; the server refuses bigger ones anyway.
const MAX_EFFECT_BYTES: u64 = 32 * 1024 * 1024;

/// What the page remembers between clicks.
#[derive(Debug, Default)]
pub struct Form {
    /// Who "Спробувати" plays on; `None` is everyone on stream.
    pub who: Option<String>,
    /// How throws land when trying.
    pub force: Force,
    /// The effect whose "Видалити" was pressed once and now asks "Точно видалити?".
    pub confirm_delete: Option<String>,
    /// Path typed when there is no file window and no drop.
    pub path: String,
}

/// "Ефекти" page messages.
#[derive(Debug, Clone)]
pub enum EffectsMsg {
    /// Choose who tries see it.
    Who(Option<String>),
    /// Choose how throws land when trying.
    Force(Force),
    /// Play an effect now.
    Try(String),
    /// Open the desktop's file window for an effect file.
    ChooseFile,
    /// The file window closed: the chosen file, if any.
    Chosen(Option<PathBuf>),
    /// The path field changed.
    Path(String),
    /// Import the typed path.
    ImportPath,
    /// The server saved an import under this id.
    Imported(Result<String, ApiError>),
    /// Save an effect's file somewhere.
    Export(String),
    /// The file was written here, or not.
    Exported(Result<PathBuf, ApiError>),
    /// Save a copy of an effect (id, name as shown) under a new name, to change it later.
    Copy(String, String),
    /// The copy was saved (name as shown), or not.
    Copied(Result<String, ApiError>),
    /// First press of "Видалити".
    AskDelete(String),
    /// "Точно видалити?" was pressed.
    Delete(String),
    /// Changed their mind.
    KeepIt,
}

/// " (копія)" in the language of a name, for copies.
fn copy_suffix(lang: &str) -> &'static str {
    match lang {
        "uk" => " (копія)",
        _ => " (copy)",
    }
}

/// The same effect file with " (копія)" or " (copy)" after its name in each language. A name
/// in one language only becomes `shown`. The server gives the copy a free id.
fn renamed_copy(bytes: &[u8], shown: &str) -> Result<Vec<u8>, ApiError> {
    use fluxtuber_format::effect::{EffectFile, read_manifest};
    let bad = |e: fluxtuber_format::effect::EffectFileError| ApiError {
        code: e.code().into(),
        detail: e.to_string(),
    };
    let file = EffectFile::read(bytes).map_err(bad)?;
    let mut json = file.manifest.json.clone();
    let add = |name: &str, suffix: &str| -> String {
        let mut out: String = name.chars().take(60 - suffix.chars().count()).collect();
        out.push_str(suffix);
        out
    };
    match &mut json["name"] {
        serde_json::Value::Object(by_lang) => {
            for (lang, name) in by_lang.iter_mut() {
                if let Some(text) = name.as_str() {
                    *name = serde_json::Value::String(add(text, copy_suffix(lang)));
                }
            }
        }
        name => *name = serde_json::Value::String(shown.chars().take(60).collect()),
    }
    let manifest_bytes = serde_json::to_vec_pretty(&json).map_err(write_failed)?;
    let copy = EffectFile {
        manifest: read_manifest(&manifest_bytes).map_err(|e| bad(e.into()))?,
        manifest_bytes,
        media: file.media,
    };
    copy.write().map_err(bad)
}

/// Where an exported file goes when there is no "save" window: the Downloads folder, else home.
fn default_export_dir() -> PathBuf {
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var_os(home_var).map_or_else(|| PathBuf::from("/"), PathBuf::from);
    let downloads = std::env::var_os("XDG_DOWNLOAD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("Downloads"));
    if downloads.is_dir() { downloads } else { home }
}

fn write_failed(e: impl std::fmt::Display) -> ApiError {
    ApiError {
        code: "write_failed".into(),
        detail: e.to_string(),
    }
}

impl App {
    pub(super) fn update_effects(&mut self, message: EffectsMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            EffectsMsg::Who(who) => {
                self.effects.who = who;
                Task::none()
            }
            EffectsMsg::Force(force) => {
                self.effects.force = force;
                Task::none()
            }
            EffectsMsg::Try(id) => {
                let (who, force) = (self.effects.who.clone(), self.effects.force);
                self.act(client.try_effect(EffectId::new(id), who, force))
            }
            EffectsMsg::ChooseFile => {
                let Some(picker) = crate::picker::Picker::installed() else {
                    return Task::none();
                };
                let title = t!("effects-choose-title");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || picker.open_effect_file(&title))
                            .await
                            .ok()
                            .flatten()
                    },
                    |path| Message::Effects(EffectsMsg::Chosen(path)),
                )
            }
            EffectsMsg::Chosen(Some(path)) => self.import_effect(path),
            EffectsMsg::Chosen(None) => Task::none(),
            EffectsMsg::Path(value) => {
                self.effects.path = value;
                Task::none()
            }
            EffectsMsg::ImportPath => {
                let path = PathBuf::from(self.effects.path.trim());
                self.import_effect(path)
            }
            EffectsMsg::Imported(Ok(id)) => {
                self.effects.path.clear();
                self.notice = Some(t!("effects-imported", id = id));
                self.refresh()
            }
            // Closing the "save" window is not a problem.
            EffectsMsg::Exported(Err(e)) if e.code == "cancelled" => Task::none(),
            EffectsMsg::Imported(Err(e)) | EffectsMsg::Exported(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
            EffectsMsg::Export(id) => {
                let picker = crate::picker::Picker::installed();
                let name = format!("{id}.fluxtuber-effect");
                let title = t!("effects-export-title");
                Task::perform(
                    async move {
                        let bytes = client.export_effect(id).await?;
                        tokio::task::spawn_blocking(move || {
                            let path = match picker {
                                Some(p) => p.save_as(&title, &name),
                                None => Some(default_export_dir().join(&name)),
                            };
                            let Some(path) = path else {
                                return Err(ApiError {
                                    code: "cancelled".into(),
                                    detail: String::new(),
                                });
                            };
                            std::fs::write(&path, bytes).map_err(write_failed)?;
                            Ok(path)
                        })
                        .await
                        .map_err(write_failed)?
                    },
                    |r| Message::Effects(EffectsMsg::Exported(r)),
                )
            }
            EffectsMsg::Exported(Ok(path)) => {
                self.notice = Some(t!("effects-exported", path = path.display().to_string()));
                Task::none()
            }
            EffectsMsg::Copy(id, name) => {
                let shown = format!("{name}{}", t!("effects-copy-suffix"));
                self.error = None;
                self.notice = None;
                Task::perform(
                    async move {
                        let bytes = client.clone().export_effect(id).await?;
                        let copy = renamed_copy(&bytes, &shown)?;
                        client.import_effect(copy).await?;
                        Ok(shown)
                    },
                    |r| Message::Effects(EffectsMsg::Copied(r)),
                )
            }
            EffectsMsg::Copied(Ok(name)) => {
                self.notice = Some(t!("effects-copied", name = name));
                self.refresh()
            }
            EffectsMsg::Copied(Err(e)) => {
                self.error = Some(e);
                Task::none()
            }
            EffectsMsg::AskDelete(id) => {
                self.effects.confirm_delete = Some(id);
                Task::none()
            }
            EffectsMsg::Delete(id) => {
                self.effects.confirm_delete = None;
                self.act(client.delete_effect(id))
            }
            EffectsMsg::KeepIt => {
                self.effects.confirm_delete = None;
                Task::none()
            }
        }
    }

    /// Sends an effect file to the server.
    pub(crate) fn import_effect(&mut self, path: PathBuf) -> Task<Message> {
        let client = self.client.clone();
        self.error = None;
        self.notice = None;
        Task::perform(
            async move {
                let bytes =
                    tokio::task::spawn_blocking(move || read_limited(&path, MAX_EFFECT_BYTES))
                        .await
                        .map_err(|e| ApiError {
                            code: "read_failed".into(),
                            detail: e.to_string(),
                        })??;
                client.import_effect(bytes).await
            },
            |r| Message::Effects(EffectsMsg::Imported(r)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_format::effect::EffectFile;

    fn exported(id: &str) -> Vec<u8> {
        let e = fluxtuber_format::effect::builtin(id).expect("built-in");
        EffectFile {
            manifest: e.clone(),
            manifest_bytes: serde_json::to_vec(&e.json).expect("json"),
            media: Default::default(),
        }
        .write()
        .expect("write")
    }

    #[test]
    fn copies_name_themselves_in_each_language() {
        let copy = renamed_copy(&exported("shake"), "ignored").expect("copy");
        let file = EffectFile::read(&copy).expect("read");
        assert_eq!(file.manifest.json["name"]["uk"], "Трусити (копія)");
        assert_eq!(file.manifest.json["name"]["en"], "Shake (copy)");
        assert_eq!(file.manifest.id, "shake", "the server picks the new id");
    }
}
