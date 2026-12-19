//! Who is in the streamer's voice channel right now, so the overlays can show only those
//! people, the way a voice call looks: friends appear when they join and leave when they go.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fluxtuber_fluxer::{LinkState, VoiceView};
use serde::Serialize;

use crate::http::AppState;

/// Who the overlays should show, sent to them as the `presence` event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Presence {
    /// The bot is connected and follows someone. When `false` the overlays show everyone, as
    /// they did before there was a bot.
    pub active: bool,
    /// Fluxer IDs in the followed person's voice channel. The followed person is always in,
    /// even outside voice, so the streamer's own avatar stays on stream.
    pub in_voice: BTreeSet<String>,
    /// Of those, people nobody can hear.
    pub muted: BTreeSet<String>,
    /// Of those, people who turned their sound off.
    pub deafened: BTreeSet<String>,
    /// Fluxer profile picture addresses of people in voice, for those not on the list.
    pub pictures: BTreeMap<String, String>,
}

impl Presence {
    /// Presence as the bot sees it, or `None` while the bot reconnects, so a short drop does
    /// not make everyone flash onto the stream and off again.
    pub fn from_view(view: &VoiceView) -> Option<Self> {
        match view.link {
            LinkState::Connected { .. } => {}
            LinkState::Off | LinkState::NeedsSetup { .. } => return Some(Self::default()),
            LinkState::Connecting | LinkState::Pairing { .. } => return None,
        }
        let Some(follow) = view.follow.clone() else {
            return Some(Self::default());
        };
        let mut presence = Self {
            active: true,
            ..Self::default()
        };
        if let Some(target) = &view.target {
            for person in view.people.iter().filter(|p| p.place == *target) {
                let id = &person.fluxer_user_id;
                presence.in_voice.insert(id.clone());
                if person.muted {
                    presence.muted.insert(id.clone());
                }
                if person.deafened {
                    presence.deafened.insert(id.clone());
                }
                if let (Some(media), Some(path)) = (&view.media, &person.picture) {
                    presence
                        .pictures
                        .insert(id.clone(), format!("{media}/{path}"));
                }
            }
        }
        presence.in_voice.insert(follow);
        Some(presence)
    }
}

/// Follows the bot's view for as long as the server runs and passes presence changes on to
/// the overlays.
pub fn start(state: &Arc<AppState>) {
    let mut view = state.fluxer.subscribe();
    let state = Arc::clone(state);
    tokio::spawn(async move {
        loop {
            let next = Presence::from_view(&view.borrow_and_update());
            if let Some(presence) = next {
                state.hub.set_presence(presence);
            }
            if view.changed().await.is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluxtuber_fluxer::{Person, Place};

    fn place(channel: &str) -> Place {
        Place {
            guild_id: "1".into(),
            channel_id: channel.into(),
        }
    }

    fn person(id: &str, channel: &str, muted: bool, deafened: bool) -> Person {
        Person {
            fluxer_user_id: id.into(),
            name: None,
            place: place(channel),
            channel_name: None,
            guild_name: None,
            muted,
            deafened,
            picture: Some(format!("avatars/{id}/ab.webp?size=320")),
        }
    }

    fn connected() -> VoiceView {
        VoiceView {
            link: LinkState::Connected { name: None },
            follow: Some("100".into()),
            target: Some(place("10")),
            media: Some("https://media.example".into()),
            people: vec![
                person("100", "10", false, false),
                person("200", "10", true, false),
                person("300", "10", true, true),
                person("400", "11", false, false),
            ],
            ..VoiceView::default()
        }
    }

    fn ids(set: &BTreeSet<String>) -> Vec<&str> {
        set.iter().map(String::as_str).collect()
    }

    #[test]
    fn only_the_followed_channel_counts() {
        let p = Presence::from_view(&connected()).expect("connected");
        assert!(p.active);
        assert_eq!(ids(&p.in_voice), ["100", "200", "300"]);
        assert_eq!(ids(&p.muted), ["200", "300"]);
        assert_eq!(ids(&p.deafened), ["300"]);
        assert_eq!(
            p.pictures.get("200").map(String::as_str),
            Some("https://media.example/avatars/200/ab.webp?size=320")
        );
        assert!(!p.pictures.contains_key("400"), "other channels stay out");
    }

    #[test]
    fn streamer_stays_when_out_of_voice() {
        let mut view = connected();
        view.target = None;
        let p = Presence::from_view(&view).expect("connected");
        assert!(p.active);
        assert_eq!(ids(&p.in_voice), ["100"]);
    }

    #[test]
    fn no_bot_shows_everyone_and_reconnects_change_nothing() {
        let off = Presence::from_view(&VoiceView::default()).expect("off");
        assert!(!off.active);
        let mut view = connected();
        view.follow = None;
        assert!(!Presence::from_view(&view).expect("no follow").active);
        view.link = LinkState::Connecting;
        assert_eq!(Presence::from_view(&view), None);
    }
}
