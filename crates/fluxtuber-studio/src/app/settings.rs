//! Settings page: language, colours, autostart, the server address and a copy of the settings
//! in one file.

use iced::Task;

use super::{App, Message};
use crate::api::Client;
use crate::i18n::{self, t};
use crate::picker::Picker;
use crate::prefs::{Prefs, ThemeChoice};
use crate::server;

/// Fields typed on the settings page.
#[derive(Debug, Default)]
pub struct Form {
    /// Server address being typed.
    pub server: String,
}

impl Form {
    /// Starts with the saved address.
    pub fn new(prefs: &Prefs) -> Self {
        Self {
            server: prefs.server.clone(),
        }
    }
}

/// Settings page messages.
#[derive(Debug, Clone)]
pub enum SettingsMsg {
    /// Show texts in this language ("uk", "en").
    Language(&'static str),
    /// Window colours.
    Theme(ThemeChoice),
    /// "Start when I log in".
    Autostart(bool),
    /// Server field changed.
    Server(String),
    /// Use the typed server address.
    SaveServer,
    /// Save a copy of the settings, avatars and effects to a file the streamer picks.
    SaveBackup,
    /// The copy was saved at this path, or why not; `None` when the chooser was closed.
    BackupSaved(Option<Result<String, String>>),
}

impl App {
    pub(super) fn update_settings(&mut self, message: SettingsMsg) -> Task<Message> {
        match message {
            SettingsMsg::Language(code) => {
                i18n::init(Some(code));
                self.prefs.language = Some(code.to_owned());
                self.prefs.save();
                Task::none()
            }
            SettingsMsg::Theme(choice) => {
                self.prefs.theme = choice;
                self.prefs.save();
                Task::none()
            }
            SettingsMsg::Autostart(on) => {
                let client = self.client.clone();
                self.act(client.set_autostart(on))
            }
            SettingsMsg::Server(value) => {
                self.settings.server = value;
                Task::none()
            }
            SettingsMsg::SaveServer => {
                let address = self.settings.server.trim().trim_end_matches('/').to_owned();
                if !(address.starts_with("http://") || address.starts_with("https://")) {
                    self.error = Some(crate::api::ApiError {
                        code: "bad_server".into(),
                        detail: address,
                    });
                    return Task::none();
                }
                self.prefs.server = address.clone();
                self.prefs.save();
                self.client = Client::new(&address);
                self.data = None;
                self.conn = super::Conn::Starting;
                Task::perform(server::ensure(self.client.clone()), Message::Found)
            }
            SettingsMsg::SaveBackup => self.save_backup(),
            SettingsMsg::BackupSaved(result) => {
                match result {
                    Some(Ok(path)) => self.notice = Some(t!("backup-saved", path = path)),
                    Some(Err(why)) => self.notice = Some(t!("backup-failed", why = why)),
                    None => {}
                }
                Task::none()
            }
        }
    }

    /// Asks where to save and fetches the copy from the server. Without a file chooser the
    /// browser downloads it instead.
    fn save_backup(&mut self) -> Task<Message> {
        let Some(picker) = Picker::installed() else {
            return Task::done(Message::OpenUrl(self.client.backup_url()));
        };
        let client = self.client.clone();
        let title = t!("backup-title");
        Task::perform(
            async move {
                let path =
                    tokio::task::spawn_blocking(move || picker.save_as(&title, BACKUP_FILE_NAME))
                        .await
                        .ok()
                        .flatten()?;
                let saved = match client.backup().await {
                    Ok(bytes) => std::fs::write(&path, bytes)
                        .map(|()| path.display().to_string())
                        .map_err(|e| e.to_string()),
                    Err(e) => Err(crate::pages::error_text(&e)),
                };
                Some(saved)
            },
            |r| Message::Settings(SettingsMsg::BackupSaved(r)),
        )
    }
}

/// The name the file chooser suggests.
const BACKUP_FILE_NAME: &str = "settings.fluxtuber-backup";
