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

/// Where a redemption came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Twitch channel points.
    Twitch,
    /// SyrnykCast points (<https://github.com/YellowHearth1/syrnykcast>).
    Syrnykcast,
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
            SourceFilter::Any => true,
            SourceFilter::Twitch => source == Source::Twitch,
            SourceFilter::Syrnykcast => source == Source::Syrnykcast,
        }
    }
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
    /// Reward title (any letter case) or the reward's id.
    pub reward: String,
    /// What plays.
    pub effect: EffectId,
    /// On whom.
    pub target: Target,
    /// Seconds before this rule may play again. Redemptions in between are skipped.
    #[serde(default)]
    pub cooldown_seconds: u32,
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

impl Rule {
    /// Whether this rule answers a reward with this id and title.
    pub fn matches_reward(&self, reward_id: &str, reward_title: &str) -> bool {
        let wanted = self.reward.trim();
        !wanted.is_empty() && (wanted == reward_id.trim() || same_text(wanted, reward_title))
    }

    /// Checks the limits. Returns a short English reason when something is wrong.
    pub fn validate(&self, valid_id: impl Fn(&str) -> bool) -> Result<(), String> {
        let reward = self.reward.trim();
        if reward.is_empty() {
            return Err("reward name is empty".into());
        }
        if reward.chars().count() > MAX_REWARD_LEN {
            return Err(format!(
                "reward name is longer than {MAX_REWARD_LEN} characters"
            ));
        }
        if !self.effect.is_well_formed() {
            return Err("effect id is 1–64 of a-z 0-9 - _".into());
        }
        if self.params.len() > MAX_PARAMS
            || self.params.keys().any(|k| !(1..=32).contains(&k.len()))
        {
            return Err(format!(
                "at most {MAX_PARAMS} effect settings with short names"
            ));
        }
        if self.cooldown_seconds > MAX_COOLDOWN_SECONDS {
            return Err(format!(
                "cooldown is longer than {MAX_COOLDOWN_SECONDS} seconds"
            ));
        }
        let person = match &self.target {
            Target::Person { fluxer_user_id } => Some(fluxer_user_id),
            Target::FromText { fallback } => fallback.as_ref(),
            Target::Everyone => None,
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
