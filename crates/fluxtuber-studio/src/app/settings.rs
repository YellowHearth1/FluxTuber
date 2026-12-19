//! Settings page: language, colours, autostart and the server address.

use iced::Task;

use super::{App, Message};
use crate::api::Client;
use crate::i18n;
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
        }
    }
}
