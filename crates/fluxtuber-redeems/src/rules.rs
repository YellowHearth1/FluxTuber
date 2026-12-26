//! Redeem rules: which reward plays which effect on whom.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::effect::EffectId;

/// Longest reward name or id a rule may hold. Twitch allows 45 characters in a title.
pub const MAX_REWARD_LEN: usize = 100;
/// Longest cooldown a rule may set: one hour.
pub const MAX_COOLDOWN_SECONDS: u32 = 3600;
/// Most rules one server keeps. Far more than a stream needs; protects the control page.
pub const MAX_RULES: usize = 100;
/// Most effect settings a rule may keep; an effect has at most this many knobs.
pub const MAX_PARAMS: usize = 8;
/// Longest time a rule's expression or toggle stays before going back: one hour.
pub const MAX_MOOD_SECONDS: u32 = 3600;

/// What a rule does to the avatar's expression or toggles (docs/PLAN-PNGTUBER.md §3.5): one
/// of the two, by the name the avatar file gives it, or the person's next avatar to switch to.
/// Avatars without such a name stay as they are, so one rule can serve friends whose files
/// differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoodAction {
    /// Switch to this expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// Switch this toggle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toggle: Option<String>,
    /// For a toggle: switch it on (`true`, the default) or off.
    #[serde(default = "yes")]
    pub on: bool,
    /// Put on the person's next avatar to switch to (their `wardrobe` on the list) instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub next_avatar: bool,
    /// Take off the costume the person wears now, such as one put on "until I take it off".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub take_off: bool,
    /// Go back to how it was after this many seconds; 0 keeps the change.
    #[serde(default)]
    pub seconds: u32,
}

impl Default for MoodAction {
    fn default() -> Self {
        Self {
            expression: None,
            toggle: None,
            on: true,
            next_avatar: false,
            take_off: false,
            seconds: 0,
        }
    }
}

impl MoodAction {
    pub fn validate(&self) -> Result<(), String> {
        let name_ok = |n: &str| {
            (1..=32).contains(&n.len())
                && n.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        };
        if self.take_off {
            if self.expression.is_some() || self.toggle.is_some() || self.next_avatar {
                return Err(
                    "a rule changes an expression, a toggle or the avatar, only one".into(),
                );
            }
            return Ok(());
        }
        match (&self.expression, &self.toggle, self.next_avatar) {
            (Some(n), None, false) | (None, Some(n), false) if name_ok(n) => {}
            (None, None, true) => {}
            (Some(_), Some(_), _) | (Some(_), _, true) | (_, Some(_), true) => {
                return Err(
                    "a rule changes an expression, a toggle or the avatar, only one".into(),
                );
            }
            _ => return Err("expression or toggle name is 1–32 of a-z 0-9 - _".into()),
        }
        if self.seconds > MAX_MOOD_SECONDS {
            return Err(format!(
                "an expression or toggle stays at most {MAX_MOOD_SECONDS} seconds"
            ));
        }
        Ok(())
    }
}

/// Where a redemption came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Twitch channel points.
    Twitch,
    /// SyrnykCast points (<https://github.com/YellowHearth1/syrnykcast>).
    Syrnykcast,
    /// A rule's own timer (`Trigger::Timer`), not a platform.
    Timer,
}

/// Which redemptions a rule listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFilter {
    /// Both Twitch and SyrnykCast.
    #[default]
    Any,
    /// Only Twitch.
    Twitch,
    /// Only SyrnykCast.
    Syrnykcast,
}

impl SourceFilter {
    /// Whether a redemption from `source` passes.
    pub fn allows(self, source: Source) -> bool {
        match self {
            SourceFilter::Any => source != Source::Timer,
            SourceFilter::Twitch => source == Source::Twitch,
            SourceFilter::Syrnykcast => source == Source::Syrnykcast,
        }
    }
}

/// What sets a rule off. A reward comes from Twitch or SyrnykCast, a timer from FluxTuber
/// itself, everything else from Twitch only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trigger {
    /// A channel points (or SyrnykCast) reward with the rule's `reward` name.
    #[default]
    Reward,
    /// Someone follows the channel.
    Follow,
    /// Someone subscribes or subscribes again, not as a gift.
    Subscribe,
    /// Someone gives at least this many subscriptions at once.
    Gift {
        /// Fewest subscriptions given.
        #[serde(default = "one")]
        at_least: u32,
    },
    /// Someone cheers at least this many bits at once.
    Cheer {
        /// Fewest bits.
        #[serde(default = "one")]
        at_least: u32,
    },
    /// A viewer writes the rule's `reward` as a command in Twitch chat: `!hat`, with anything
    /// after it as the viewer's text.
    Command,
    /// Another channel raids with at least this many viewers.
    Raid {
        /// Fewest viewers.
        #[serde(default = "one")]
        at_least: u32,
    },
    /// Every so many seconds, give or take `spread_seconds`, while the program runs: a
    /// sparkle every half minute, or an ear that twitches now and then.
    Timer {
        /// Seconds between two plays on average.
        #[serde(default = "minute")]
        every_seconds: u32,
        /// Up to this many seconds earlier or later each time, so it does not tick like a
        /// clock; 0 (not written) plays on the dot.
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        spread_seconds: u32,
    },
}

/// The shortest gap a timer rule may have.
pub const MIN_TIMER_SECONDS: u32 = 10;

/// The longest gap a timer rule may have: a day.
pub const MAX_TIMER_SECONDS: u32 = 86_400;

fn minute() -> u32 {
    60
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// The most a trigger's "at least" may be: far beyond any real cheer, gift or raid.
pub const MAX_AT_LEAST: u32 = 1_000_000;

impl Trigger {
    /// A reward, the kind every older rule has; not written to files.
    pub fn is_reward(&self) -> bool {
        *self == Self::Reward
    }

    /// The trigger's "at least", or 0 for triggers without one.
    pub fn at_least(self) -> u32 {
        match self {
            Self::Gift { at_least } | Self::Cheer { at_least } | Self::Raid { at_least } => {
                at_least
            }
            _ => 0,
        }
    }

    /// The timer's gap and spread, for timer rules.
    pub fn timer(self) -> Option<(u32, u32)> {
        match self {
            Self::Timer {
                every_seconds,
                spread_seconds,
            } => Some((every_seconds, spread_seconds)),
            _ => None,
        }
    }

    /// Whether this trigger answers what happened. Timers answer only their own rule, which
    /// [`crate::dispatch::find_rule`] picks by id.
    pub fn matches(self, happened: Happened) -> bool {
        match (self, happened) {
            (Self::Follow, Happened::Follow)
            | (Self::Subscribe, Happened::Subscribe)
            | (Self::Command, Happened::Command) => true,
            (Self::Gift { at_least }, Happened::Gift { count }) => count >= at_least,
            (Self::Cheer { at_least }, Happened::Cheer { bits }) => bits >= at_least,
            (Self::Raid { at_least }, Happened::Raid { viewers }) => viewers >= at_least,
            _ => false,
        }
    }
}

/// The longest chat command, without its `!`.
pub const MAX_COMMAND: usize = 25;

/// A command as a rule or a chat message writes it, without the `!` in front: `!hat` and `hat`
/// both give `hat`. `None` for anything that is not one word of letters, digits or `_`.
pub fn command_word(text: &str) -> Option<String> {
    let word = text.trim();
    let word = word.strip_prefix('!').unwrap_or(word);
    let ok = !word.is_empty()
        && word.chars().count() <= MAX_COMMAND
        && word.chars().all(|c| c.is_alphanumeric() || c == '_');
    ok.then(|| word.to_owned())
}

/// What happened on the platform, besides a reward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Happened {
    /// A reward was redeemed.
    #[default]
    Reward,
    /// Someone followed.
    Follow,
    /// Someone subscribed, not as a gift.
    Subscribe,
    /// Someone gave this many subscriptions.
    Gift {
        /// Subscriptions given.
        count: u32,
    },
    /// Someone cheered this many bits.
    Cheer {
        /// Bits.
        bits: u32,
    },
    /// A viewer wrote a command in chat; the redemption's `reward_title` is the command
    /// without `!`, its `input` the rest of the message.
    Command,
    /// A raid came with this many viewers.
    Raid {
        /// Viewers.
        viewers: u32,
    },
    /// A timer rule's time came; the redemption's `reward_id` is the rule's id.
    Timer,
}

fn one() -> u32 {
    1
}

/// Whose avatar the effect plays on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// Always the same person, by Fluxer ID.
    Person {
        /// Fluxer user ID.
        fluxer_user_id: String,
    },
    /// The viewer types a name or Fluxer ID when redeeming ("bonk Olya").
    FromText {
        /// Fluxer ID used when the text names nobody on stream. `None` means nothing plays.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<String>,
    },
    /// Everyone shown on stream at once.
    Everyone,
    /// Everyone on stream who is speaking when the reward comes in. Nothing plays while
    /// everybody is quiet.
    Speaking,
    /// Everyone on stream who is quiet at that moment: for a timer that should not cut in
    /// while someone talks.
    Quiet,
    /// One person on stream, picked at random each time.
    Random,
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Made by the server; the control page sends it back unchanged.
    #[serde(default)]
    pub id: String,
    /// Switched on.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Which platform.
    #[serde(default)]
    pub source: SourceFilter,
    /// What sets the rule off; a reward unless written otherwise.
    #[serde(default, skip_serializing_if = "Trigger::is_reward")]
    pub trigger: Trigger,
    /// Reward title (any letter case) or the reward's id. Empty for other triggers.
    #[serde(default)]
    pub reward: String,
    /// What plays; empty when the rule only changes the expression or a toggle.
    #[serde(default)]
    pub effect: EffectId,
    /// What it does to the avatar's expression or toggles, besides the effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<MoodAction>,
    /// On whom.
    pub target: Target,
    /// Seconds before this rule may play again. Redemptions in between are skipped.
    #[serde(default)]
    pub cooldown_seconds: u32,
    /// Seconds before the same viewer may set this rule off again; others still can. Viewers
    /// are told apart by their name on the platform. 0 (not written) means no such limit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub viewer_cooldown_seconds: u32,
    /// Mark the SyrnykCast redemption as done once the effect played.
    #[serde(default)]
    pub mark_done: bool,
    /// The rule's own values for the effect's knobs, like `{"hit_chance": 40}`. The server
    /// clamps them to the effect's ranges when it plays.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, serde_json::Number>,
}

fn yes() -> bool {
    true
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl Rule {
    /// Whether this rule answers the chat command `word` (written without `!`).
    pub fn matches_command(&self, word: &str) -> bool {
        command_word(&self.reward).is_some_and(|w| same_text(&w, word))
    }

    /// Whether this rule answers a reward with this id and title.
    pub fn matches_reward(&self, reward_id: &str, reward_title: &str) -> bool {
        let wanted = self.reward.trim();
        !wanted.is_empty() && (wanted == reward_id.trim() || same_text(wanted, reward_title))
    }

    /// Checks the limits. Returns a short English reason when something is wrong.
    pub fn validate(&self, valid_id: impl Fn(&str) -> bool) -> Result<(), String> {
        let reward = self.reward.trim();
        match self.trigger {
            Trigger::Reward if reward.is_empty() => return Err("reward name is empty".into()),
            Trigger::Command if command_word(reward).is_none() => {
                return Err(format!(
                    "a command is 1 to {MAX_COMMAND} letters, digits or _, like !hat"
                ));
            }
            Trigger::Gift { at_least }
            | Trigger::Cheer { at_least }
            | Trigger::Raid { at_least }
                if !(1..=MAX_AT_LEAST).contains(&at_least) =>
            {
                return Err(format!("\"at least\" is 1 to {MAX_AT_LEAST}"));
            }
            Trigger::Timer {
                every_seconds,
                spread_seconds,
            } => {
                if !(MIN_TIMER_SECONDS..=MAX_TIMER_SECONDS).contains(&every_seconds) {
                    return Err(format!(
                        "a timer plays every {MIN_TIMER_SECONDS} to {MAX_TIMER_SECONDS} seconds"
                    ));
                }
                if spread_seconds >= every_seconds {
                    return Err("a timer's spread is less than its gap".into());
                }
            }
            _ => {}
        }
        if reward.chars().count() > MAX_REWARD_LEN {
            return Err(format!(
                "reward name is longer than {MAX_REWARD_LEN} characters"
            ));
        }
        if self.effect.is_none() && self.mood.is_none() {
            return Err("a rule needs an effect, an expression or a toggle".into());
        }
        if !self.effect.is_none() && !self.effect.is_well_formed() {
            return Err("effect id is 1–64 of a-z 0-9 - _".into());
        }
        if let Some(mood) = &self.mood {
            mood.validate()?;
        }
        if self.params.len() > MAX_PARAMS
            || self.params.keys().any(|k| !(1..=32).contains(&k.len()))
        {
            return Err(format!(
                "at most {MAX_PARAMS} effect settings with short names"
            ));
        }
        if self.cooldown_seconds > MAX_COOLDOWN_SECONDS
            || self.viewer_cooldown_seconds > MAX_COOLDOWN_SECONDS
        {
            return Err(format!(
                "cooldown is longer than {MAX_COOLDOWN_SECONDS} seconds"
            ));
        }
        let person = match &self.target {
            Target::Person { fluxer_user_id } => Some(fluxer_user_id),
            Target::FromText { fallback } => fallback.as_ref(),
            Target::Everyone | Target::Speaking | Target::Quiet | Target::Random => None,
        };
        if let Some(id) = person
            && !valid_id(id)
        {
            return Err("Fluxer ID must be a number".into());
        }
        Ok(())
    }
}

/// Compares two texts the way people type them: ignoring letter case and outer spaces.
pub fn same_text(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}
