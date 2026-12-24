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

    /// The items for this way of streaming.
    pub fn for_way(way: Way) -> &'static [Item] {
        match way {
            Way::Fluxer => &Self::FLUXER,
            Way::Solo => &Self::SOLO,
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
            Item::Mic => d.mic_pages > 0,
            Item::Obs => d.fluxer.listening || self.obs_link_copied,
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
        data.mic_pages = 1;
        assert_eq!(facts(&data, false).next(), Some(Item::Obs));
        assert_eq!(facts(&data, true).next(), None);
        assert!(!Item::SOLO.contains(&Item::Token));
    }
}
