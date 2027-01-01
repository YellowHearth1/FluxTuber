//! The start page's list of what is set up. Pure, so it is easy to test.

use crate::api::{Link, Snapshot};
use crate::prefs::Way;

/// One thing to set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// The server answers.
    Server,
    /// Someone is on the stream roster.
    Roster,
    /// The bot's token is saved.
    Token,
    /// The bot knows whom to follow.
    Follow,
    /// The bot sits in a voice channel.
    InVoice,
    /// The microphone page is open and listening (streaming without Fluxer).
    Mic,
    /// FluxTuber was started with a public door for the room.
    Door,
    /// Friends can sign in with Fluxer: the bot token and the client secret are set.
    SignIn,
    /// An invite is open or a friend is already in.
    Invite,
    /// The OBS link is in OBS.
    Obs,
    /// Twitch or SyrnykCast is connected (optional).
    Rewards,
}

impl Item {
    /// The items for streaming with Fluxer voice, in the order a beginner does them.
    pub const FLUXER: [Item; 7] = [
        Item::Server,
        Item::Roster,
        Item::Token,
        Item::Follow,
        Item::InVoice,
        Item::Obs,
        Item::Rewards,
    ];

    /// The items for streaming alone with the microphone page.
    pub const SOLO: [Item; 5] = [
        Item::Server,
        Item::Roster,
        Item::Mic,
        Item::Obs,
        Item::Rewards,
    ];

    /// The items for streaming with friends in the room.
    pub const ROOM: [Item; 8] = [
        Item::Server,
        Item::Roster,
        Item::Mic,
        Item::Door,
        Item::SignIn,
        Item::Invite,
        Item::Obs,
        Item::Rewards,
    ];

    /// The items for this way of streaming.
    pub fn for_way(way: Way) -> &'static [Item] {
        match way {
            Way::Fluxer => &Self::FLUXER,
            Way::Solo => &Self::SOLO,
            Way::Room => &Self::ROOM,
        }
    }

    /// The stream works without this.
    pub fn optional(self) -> bool {
        self == Item::Rewards
    }
}

/// What is done, given what the server says.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// The server answers.
    pub online: bool,
    /// Latest data, if any.
    pub data: Option<&'a Snapshot>,
    /// The streamer copied the OBS link from this window.
    pub obs_link_copied: bool,
    /// How the streamer streams.
    pub way: Way,
}

impl Facts<'_> {
    /// Whether an item is done.
    pub fn done(&self, item: Item) -> bool {
        let Some(d) = self.data.filter(|_| self.online) else {
            return false;
        };
        match item {
            Item::Server => true,
            Item::Roster => !d.participants.is_empty(),
            Item::Token => d.fluxer.has_token,
            Item::Follow => d.fluxer.follow.is_some(),
            Item::InVoice => d.fluxer.bot.joined,
            // The microphone page in a browser, or the microphone in the program.
            Item::Mic => d.mic_pages > 0 || d.local_mic.status.listening,
            Item::Door => d.room.door.open,
            Item::SignIn => d.room.door.ready,
            Item::Invite => !d.room.members.is_empty() || d.room.invites.iter().any(|i| i.open),
            Item::Obs => d.fluxer.listening || d.overlays > 0 || self.obs_link_copied,
            Item::Rewards => {
                matches!(d.rewards.twitch.link, Link::Connected { .. })
                    || matches!(d.rewards.syrnykcast.link, Link::Connected { .. })
            }
        }
    }

    /// The first required item that is not done yet.
    pub fn next(&self) -> Option<Item> {
        Item::for_way(self.way)
            .iter()
            .copied()
            .find(|&i| !i.optional() && !self.done(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Participant;

    #[test]
    fn offline_means_nothing_is_done() {
        let data = Snapshot::default();
        let facts = Facts {
            online: false,
            data: Some(&data),
            obs_link_copied: true,
            way: Way::Fluxer,
        };
        assert!(Item::FLUXER.iter().all(|&i| !facts.done(i)));
        assert_eq!(facts.next(), Some(Item::Server));
    }

    #[test]
    fn steps_tick_themselves_in_order() {
        fn facts(d: &Snapshot) -> Facts<'_> {
            Facts {
                online: true,
                data: Some(d),
                obs_link_copied: false,
                way: Way::Fluxer,
            }
        }
        let mut data = Snapshot::default();
        assert_eq!(facts(&data).next(), Some(Item::Roster));
        data.participants.push(Participant {
            fluxer_user_id: "1".into(),
            display_name: "Я".into(),
            avatar: "example-rig".into(),
            visible: true,
            wardrobe: Vec::new(),
            voice: Default::default(),
            voice_delay_ms: 0,
        });
        assert_eq!(facts(&data).next(), Some(Item::Token));
        data.fluxer.has_token = true;
        data.fluxer.follow = Some("1".into());
        data.fluxer.bot.joined = true;
        assert_eq!(facts(&data).next(), Some(Item::Obs));
        data.fluxer.listening = true;
        assert_eq!(facts(&data).next(), None);
        assert!(!facts(&data).done(Item::Rewards), "rewards are optional");
    }

    #[test]
    fn streaming_alone_needs_the_microphone_page_instead_of_the_bot() {
        let mut data = Snapshot::default();
        data.participants.push(Participant {
            fluxer_user_id: "1".into(),
            display_name: "Я".into(),
            avatar: "example-rig".into(),
            visible: true,
            wardrobe: Vec::new(),
            voice: Default::default(),
            voice_delay_ms: 0,
        });
        fn facts(d: &Snapshot, copied: bool) -> Facts<'_> {
            Facts {
                online: true,
                data: Some(d),
                obs_link_copied: copied,
                way: Way::Solo,
            }
        }
        assert_eq!(facts(&data, false).next(), Some(Item::Mic), "no bot steps");
        // The microphone in the program counts as much as the page in a browser.
        data.local_mic.status.listening = true;
        assert_eq!(facts(&data, false).next(), Some(Item::Obs));
        data.local_mic.status.listening = false;
        data.mic_pages = 1;
        assert_eq!(facts(&data, false).next(), Some(Item::Obs));
        assert_eq!(facts(&data, true).next(), None);
        // An overlay open in OBS counts without copying the link from here.
        data.overlays = 1;
        assert_eq!(facts(&data, false).next(), None);
        assert!(!Item::SOLO.contains(&Item::Token));
    }

    #[test]
    fn the_room_needs_a_door_a_sign_in_and_an_invite() {
        let mut data = Snapshot::default();
        data.participants.push(Participant {
            fluxer_user_id: "1".into(),
            display_name: "Я".into(),
            avatar: "example-rig".into(),
            visible: true,
            wardrobe: Vec::new(),
            voice: Default::default(),
            voice_delay_ms: 0,
        });
        data.mic_pages = 1;
        fn facts(d: &Snapshot) -> Facts<'_> {
            Facts {
                online: true,
                data: Some(d),
                obs_link_copied: true,
                way: Way::Room,
            }
        }
        assert_eq!(facts(&data).next(), Some(Item::Door));
        data.room.door.open = true;
        assert_eq!(facts(&data).next(), Some(Item::SignIn));
        data.room.door.ready = true;
        assert_eq!(facts(&data).next(), Some(Item::Invite));
        data.room.invites.push(crate::api::InviteView {
            id: "a".into(),
            label: String::new(),
            uses_left: None,
            expires_at: None,
            auto_approve: false,
            used: 0,
            open: false,
        });
        assert_eq!(facts(&data).next(), Some(Item::Invite), "a used-up invite");
        data.room.invites[0].open = true;
        assert_eq!(facts(&data).next(), None);
        assert!(!Item::ROOM.contains(&Item::Token), "no Fluxer voice steps");
    }
}
