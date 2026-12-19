//! The start page's list of what is set up. Pure, so it is easy to test.

use crate::api::{Link, Snapshot};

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
    /// The OBS link is in OBS.
    Obs,
    /// Twitch or SyrnykCast is connected (optional).
    Rewards,
}

impl Item {
    /// All items in the order a beginner does them.
    pub const ALL: [Item; 7] = [
        Item::Server,
        Item::Roster,
        Item::Token,
        Item::Follow,
        Item::InVoice,
        Item::Obs,
        Item::Rewards,
    ];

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
            Item::Obs => d.fluxer.listening || self.obs_link_copied,
            Item::Rewards => {
                matches!(d.rewards.twitch.link, Link::Connected { .. })
                    || matches!(d.rewards.syrnykcast.link, Link::Connected { .. })
            }
        }
    }

    /// The first required item that is not done yet.
    pub fn next(&self) -> Option<Item> {
        Item::ALL
            .into_iter()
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
        };
        assert!(Item::ALL.iter().all(|&i| !facts.done(i)));
        assert_eq!(facts.next(), Some(Item::Server));
    }

    #[test]
    fn steps_tick_themselves_in_order() {
        fn facts(d: &Snapshot) -> Facts<'_> {
            Facts {
                online: true,
                data: Some(d),
                obs_link_copied: false,
            }
        }
        let mut data = Snapshot::default();
        assert_eq!(facts(&data).next(), Some(Item::Roster));
        data.participants.push(Participant {
            fluxer_user_id: "1".into(),
            display_name: "Я".into(),
            avatar: "example-rig".into(),
            visible: true,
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
}
