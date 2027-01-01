//! Avatars page: who is on stream with which avatar, and importing avatar files.

use std::path::PathBuf;

use iced::Task;

use super::{App, Message};
use crate::api::{ApiError, CostumeChoice, MAX_IMPORT_BYTES, Participant};
use crate::i18n::t;

/// Longest Fluxer ID with its server address: 20 digits, `@` and a host name.
const MAX_ID_LEN: usize = 300;

/// Fields typed on the avatars page.
#[derive(Debug, Default)]
pub struct Form {
    /// Path to an avatar file, typed in "Вручну" (where dropping a file does not work).
    pub path: String,
    /// New person: Fluxer ID.
    pub new_id: String,
    /// New person: name.
    pub new_name: String,
}

/// Avatars page messages.
#[derive(Debug, Clone)]
pub enum RosterMsg {
    /// Give a person another avatar.
    SetAvatar(String, String),
    /// Tick an avatar on or off in a person's list to switch between: Fluxer ID, avatar id.
    Wardrobe(String, String, bool),
    /// Put on a person's next avatar from that list.
    NextAvatar(String),
    /// Show or hide a person on stream.
    ToggleVisible(String),
    /// Choose where a person's talking comes from.
    Voice(String, crate::api::VoiceFrom),
    /// The voice delay slider moved.
    Delay(String, u16),
    /// The voice delay slider was let go: save it.
    DelaySave,
    /// Take a person off the roster.
    Remove(String),
    /// Path field changed.
    Path(String),
    /// Import the file at the typed path.
    ImportPath,
    /// Ask the desktop's file window for an avatar file.
    ChooseFile,
    /// The file window closed: the chosen file, if any.
    Chosen(Option<PathBuf>),
    /// New person fields changed.
    NewId(String),
    /// New person name changed.
    NewName(String),
    /// Add the typed person.
    Add,
    /// Add the streamer themselves, for streaming without Fluxer: no Fluxer ID needed.
    AddMe,
    /// What a person wears for an effect's costume: effect id, Fluxer ID, and the choice
    /// (`None` goes back to the effect's own costume).
    Costume(String, String, Option<CostumeChoice>),
    /// A person's expression, by Fluxer ID; `None` is the avatar as drawn.
    Expression(String, Option<String>),
    /// Switch one of a person's toggles: Fluxer ID, toggle name, on or off.
    Toggle(String, String, bool),
}

/// The id given to the streamer added without Fluxer. Fluxer's own ids are far longer, so it
/// never stands for someone in a voice channel.
pub const ME: &str = "1";

/// The one person who should wear a newly imported avatar: when the list holds just one
/// person and they still wear an example, the import is plainly their own avatar.
pub fn wears_new(data: &crate::api::Snapshot, new_avatar: &str) -> Option<Participant> {
    let [only] = data.participants.as_slice() else {
        return None;
    };
    let example = data
        .avatars
        .iter()
        .any(|a| a.id == only.avatar && a.builtin);
    (example && !new_avatar.is_empty() && only.avatar != new_avatar).then(|| only.clone())
}

fn find(app: &App, id: &str) -> Option<Participant> {
    app.data
        .as_ref()?
        .participants
        .iter()
        .find(|p| p.fluxer_user_id == id)
        .cloned()
}

impl App {
    /// Puts a newly added avatar on the only person when they still wear an example, says so
    /// under the notice already shown, and refreshes.
    pub(super) fn wear_new(&mut self, new_avatar: &str) -> Task<Message> {
        let Some(p) = self.data.as_ref().and_then(|d| wears_new(d, new_avatar)) else {
            return self.refresh();
        };
        let mut notice = self.notice.take().unwrap_or_default();
        if !notice.is_empty() {
            notice.push('\n');
        }
        notice.push_str(&t!("import-put-on"));
        self.notice = Some(notice);
        // Not through a plain save, whose "Saved." would replace the notice.
        let client = self.client.clone();
        Task::perform(
            client.put_participant(Participant {
                avatar: new_avatar.to_owned(),
                ..p
            }),
            Message::Switched,
        )
    }

    pub(super) fn update_roster(&mut self, message: RosterMsg) -> Task<Message> {
        let client = self.client.clone();
        match message {
            RosterMsg::SetAvatar(id, avatar) => match find(self, &id) {
                Some(p) => self.act(client.put_participant(Participant { avatar, ..p })),
                None => Task::none(),
            },
            RosterMsg::Wardrobe(id, avatar, on) => match find(self, &id) {
                Some(p) => {
                    let wardrobe = ticked(&p, &avatar, on);
                    self.act(client.put_participant(Participant { wardrobe, ..p }))
                }
                None => Task::none(),
            },
            RosterMsg::NextAvatar(id) => self.act(client.next_avatar(id)),
            RosterMsg::ToggleVisible(id) => match find(self, &id) {
                Some(p) => self.act(client.put_participant(Participant {
                    visible: !p.visible,
                    ..p
                })),
                None => Task::none(),
            },
            RosterMsg::Voice(id, voice) => match find(self, &id) {
                Some(p) => self.act(client.put_participant(Participant { voice, ..p })),
                None => Task::none(),
            },
            RosterMsg::Delay(id, ms) => {
                self.voice_delay = Some((id, ms));
                Task::none()
            }
            RosterMsg::DelaySave => match self.voice_delay.take() {
                Some((id, voice_delay_ms)) => match find(self, &id) {
                    Some(p) => self.act(client.put_participant(Participant {
                        voice_delay_ms,
                        ..p
                    })),
                    None => Task::none(),
                },
                None => Task::none(),
            },
            RosterMsg::Remove(id) => {
                self.undo = find(self, &id).map(super::undo::Undo::Person);
                self.act(client.delete_participant(id))
            }
            RosterMsg::Costume(effect, person, choice) => {
                self.act(client.set_costume_choice(effect, person, choice))
            }
            RosterMsg::Expression(person, expression) => {
                self.act(client.set_expression(person, expression))
            }
            RosterMsg::Toggle(person, toggle, on) => {
                self.act(client.set_toggle(person, toggle, on))
            }
            RosterMsg::Path(value) => {
                self.roster.path = value;
                Task::none()
            }
            RosterMsg::ImportPath => {
                let path = PathBuf::from(self.roster.path.trim());
                self.import_file(path)
            }
            RosterMsg::ChooseFile => {
                let Some(picker) = crate::picker::Picker::installed() else {
                    return Task::none();
                };
                let title = t!("library-choose-title");
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || picker.open_avatar_file(&title))
                            .await
                            .ok()
                            .flatten()
                    },
                    |path| Message::Roster(RosterMsg::Chosen(path)),
                )
            }
            RosterMsg::Chosen(Some(path)) => self.import_file(path),
            RosterMsg::Chosen(None) => Task::none(),
            RosterMsg::NewId(value) => {
                // A number, or number@server for someone on another Fluxer server.
                self.roster.new_id = value
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '-' | ':'))
                    .map(|c| c.to_ascii_lowercase())
                    .take(MAX_ID_LEN)
                    .collect();
                Task::none()
            }
            RosterMsg::NewName(value) => {
                self.roster.new_name = value;
                Task::none()
            }
            RosterMsg::Add => {
                let person = Participant {
                    fluxer_user_id: std::mem::take(&mut self.roster.new_id),
                    display_name: std::mem::take(&mut self.roster.new_name).trim().to_owned(),
                    avatar: super::fluxer::first_avatar(self),
                    visible: true,
                    wardrobe: Vec::new(),
                    voice: Default::default(),
                    voice_delay_ms: 0,
                };
                self.act(client.put_participant(person))
            }
            RosterMsg::AddMe => {
                let person = Participant {
                    fluxer_user_id: ME.to_owned(),
                    display_name: t!("roster-me-name"),
                    avatar: super::fluxer::first_avatar(self),
                    visible: true,
                    wardrobe: Vec::new(),
                    voice: Default::default(),
                    voice_delay_ms: 0,
                };
                // The microphone in the program speaks for them too, unless it already speaks
                // for someone.
                let mut mic = self.local_mic_settings();
                let set_mic = mic.person.is_none();
                mic.person = Some(ME.to_owned());
                self.act(async move {
                    client.clone().put_participant(person).await?;
                    if set_mic {
                        client.clone().set_local_mic(mic).await?;
                    }
                    // The camera follows them too, unless it already follows someone. Read
                    // fresh, so nothing else on the camera page changes.
                    let face = client.clone().face().await?.settings;
                    if face.person.is_none() {
                        client
                            .set_face(crate::api::FaceSettings {
                                person: Some(ME.to_owned()),
                                ..face
                            })
                            .await?;
                    }
                    Ok(())
                })
            }
        }
    }

    /// Reads a file off the UI thread and sends it to the server's importer.
    pub(crate) fn import_file(&mut self, path: PathBuf) -> Task<Message> {
        let client = self.client.clone();
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.error = None;
        self.notice = None;
        let import = async move {
            let bytes = tokio::task::spawn_blocking(move || {
                read_limited(&path, MAX_IMPORT_BYTES)
                    .map(|bytes| super::plus_settings::with_settings(&path, bytes))
            })
            .await
            .map_err(|e| ApiError {
                code: "read_failed".into(),
                detail: e.to_string(),
            })??;
            client.import(bytes, name).await
        };
        Task::perform(import, Message::Imported)
    }
}

/// Reads a whole file of at most `limit` bytes.
pub(super) fn read_limited(path: &std::path::Path, limit: u64) -> Result<Vec<u8>, ApiError> {
    let fail = |code: &str, detail: String| ApiError {
        code: code.into(),
        detail,
    };
    let meta = std::fs::metadata(path).map_err(|e| fail("read_failed", e.to_string()))?;
    if !meta.is_file() {
        return Err(fail("read_failed", path.display().to_string()));
    }
    if meta.len() > limit {
        return Err(fail("too_big", meta.len().to_string()));
    }
    std::fs::read(path).map_err(|e| fail("read_failed", e.to_string()))
}

/// The list after `avatar` is ticked on or off: the worn one stays first, and a list with only
/// the worn one is no list.
pub fn ticked(p: &Participant, avatar: &str, on: bool) -> Vec<String> {
    let mut list: Vec<String> = p.wardrobe.clone();
    if !list.contains(&p.avatar) {
        list.insert(0, p.avatar.clone());
    }
    if !on {
        list.retain(|a| a != avatar || a == &p.avatar);
    } else if !list.iter().any(|a| a == avatar) {
        list.push(avatar.to_owned());
    }
    if list.len() < 2 {
        list.clear();
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(avatar: &str, wardrobe: &[&str]) -> Participant {
        Participant {
            fluxer_user_id: "1".into(),
            display_name: "A".into(),
            avatar: avatar.into(),
            visible: true,
            wardrobe: wardrobe.iter().map(|s| (*s).to_owned()).collect(),
            voice: Default::default(),
            voice_delay_ms: 0,
        }
    }

    #[test]
    fn a_new_avatar_replaces_the_example_of_the_only_person() {
        let avatar = |id: &str, builtin| crate::api::Avatar {
            id: id.into(),
            builtin,
            ..Default::default()
        };
        let mut data = crate::api::Snapshot {
            avatars: vec![avatar("example-rig", true), avatar("mine", false)],
            participants: vec![person("example-rig", &[])],
            ..Default::default()
        };
        assert_eq!(
            wears_new(&data, "new").map(|p| p.fluxer_user_id),
            Some("1".into())
        );
        assert!(
            wears_new(&data, "").is_none(),
            "an old server names no avatar"
        );
        data.participants[0].avatar = "mine".into();
        assert!(wears_new(&data, "new").is_none(), "their own avatar stays");
        data.participants[0].avatar = "example-rig".into();
        data.participants.push(Participant {
            fluxer_user_id: "2".into(),
            ..person("example-rig", &[])
        });
        assert!(
            wears_new(&data, "new").is_none(),
            "with two people it is not clear whose"
        );
    }

    #[test]
    fn the_worn_avatar_stays_in_the_list() {
        assert_eq!(ticked(&person("a", &[]), "b", true), ["a", "b"]);
        assert_eq!(
            ticked(&person("a", &["a", "b"]), "c", true),
            ["a", "b", "c"]
        );
        assert!(
            ticked(&person("a", &["a", "b"]), "b", false).is_empty(),
            "only the worn one left"
        );
        assert_eq!(
            ticked(&person("b", &["a", "b", "c"]), "b", false),
            ["a", "b", "c"]
        );
        assert_eq!(
            ticked(&person("b", &["a", "b", "c"]), "a", false),
            ["b", "c"]
        );
    }
}
