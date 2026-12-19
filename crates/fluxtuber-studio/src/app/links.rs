//! Rewards page: connecting Twitch and SyrnykCast. The server does the sign-in; the window
//! sends the Client ID or site address and then shows the code and page to approve it on.

use iced::Task;

use super::{App, Message};

/// What is typed into the two connect forms. Empty means "the one used last time".
#[derive(Debug, Default)]
pub struct Form {
    /// Twitch app Client ID.
    pub twitch_id: String,
    /// SyrnykCast site address.
    pub syrnykcast_url: String,
}

/// Connect form messages.
#[derive(Debug, Clone)]
pub enum LinksMsg {
    /// Client ID field changed.
    TwitchId(String),
    /// Site address field changed.
    SyrnykcastUrl(String),
    /// Start Twitch sign-in.
    ConnectTwitch,
    /// Start SyrnykCast pairing.
    ConnectSyrnykcast,
    /// Stop and forget Twitch.
    DisconnectTwitch,
    /// Stop and forget SyrnykCast.
    DisconnectSyrnykcast,
}

/// The typed value, or the saved one when nothing was typed.
pub fn typed_or_saved(typed: &str, saved: Option<&str>) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        saved
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    } else {
        Some(typed.to_owned())
    }
}

impl App {
    pub(super) fn update_links(&mut self, message: LinksMsg) -> Task<Message> {
        let client = self.client.clone();
        let rewards = self.data.as_ref().map(|d| &d.rewards);
        match message {
            LinksMsg::TwitchId(value) => {
                self.links.twitch_id = value;
                Task::none()
            }
            LinksMsg::SyrnykcastUrl(value) => {
                self.links.syrnykcast_url = value;
                Task::none()
            }
            LinksMsg::ConnectTwitch => {
                let saved = rewards.and_then(|r| r.twitch.client_id.as_deref());
                match typed_or_saved(&self.links.twitch_id, saved) {
                    Some(id) => self.act(client.connect_twitch(id)),
                    None => Task::none(),
                }
            }
            LinksMsg::ConnectSyrnykcast => {
                let saved = rewards.and_then(|r| r.syrnykcast.url.as_deref());
                match typed_or_saved(&self.links.syrnykcast_url, saved) {
                    Some(url) => self.act(client.connect_syrnykcast(url)),
                    None => Task::none(),
                }
            }
            LinksMsg::DisconnectTwitch => self.act(client.disconnect_twitch()),
            LinksMsg::DisconnectSyrnykcast => self.act(client.disconnect_syrnykcast()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::typed_or_saved;

    #[test]
    fn an_empty_field_uses_the_saved_value() {
        assert_eq!(typed_or_saved("  ", Some("abc")), Some("abc".into()));
        assert_eq!(typed_or_saved(" new ", Some("abc")), Some("new".into()));
        assert_eq!(typed_or_saved("", None), None);
        assert_eq!(typed_or_saved("", Some(" ")), None);
    }
}
