//! Viewer rewards on the server: the rules, the Twitch and SyrnykCast links and the log of
//! recent redemptions.

use std::collections::BTreeMap;

use fluxtuber_redeems::{EffectId, Rule, Source};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, Client, CostumeChoice, EffectSummary, Link};

/// One outside platform for viewer rewards.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Platform {
    /// Link state.
    #[serde(default)]
    pub link: Link,
    /// Twitch app Client ID last used (public, not a secret).
    #[serde(default)]
    pub client_id: Option<String>,
    /// SyrnykCast site address last used.
    #[serde(default)]
    pub url: Option<String>,
    /// Twitch: the rules need a permission the sign-in did not give, so sign in again.
    #[serde(default)]
    pub sign_in_again: bool,
}

/// Viewer rewards, as far as the window shows them now.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Rewards {
    /// Which reward plays which effect on whom.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// SyrnykCast link.
    #[serde(default)]
    pub syrnykcast: Platform,
    /// Twitch link.
    #[serde(default)]
    pub twitch: Platform,
    /// Recent redemptions, newest first.
    #[serde(default)]
    pub log: Vec<RewardLog>,
    /// Every effect the server can play: the built-ins first, then the streamer's own.
    #[serde(default)]
    pub effects: Vec<EffectSummary>,
    /// Costumes picked per person, by effect id and then Fluxer ID.
    #[serde(default)]
    pub costume_overrides: BTreeMap<String, BTreeMap<String, CostumeChoice>>,
}

/// One redemption the server handled.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RewardLog {
    /// Unix milliseconds.
    pub at: i64,
    /// Platform.
    pub source: Source,
    /// Reward title.
    pub reward: String,
    /// For anything but a reward: `follow`, `subscribe`, `gift`, `cheer` or `raid`.
    #[serde(default)]
    pub trigger: Option<String>,
    /// How many subscriptions, bits or viewers came with it.
    #[serde(default)]
    pub amount: Option<u32>,
    /// Viewer name.
    pub viewer: String,
    /// What happened.
    pub outcome: RewardOutcome,
}

/// What a redemption did.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum RewardOutcome {
    /// An effect played on these Fluxer IDs.
    Fired {
        /// The effect.
        effect: EffectId,
        /// Who it played on.
        #[serde(default)]
        targets: Vec<String>,
    },
    /// Nothing played; the reason code.
    Skipped {
        /// `duplicate`, `no_rule`, `cooldown`, `viewer_cooldown`, `too_many` or `no_target`.
        reason: String,
    },
}

impl Client {
    /// Saves the whole rule list; the server answers with it as stored.
    pub async fn set_rules(self, rules: Vec<Rule>) -> Result<Vec<Rule>, ApiError> {
        let body = serde_json::to_value(rules).map_err(|e| ApiError {
            code: "protocol".into(),
            detail: e.to_string(),
        })?;
        self.put("/api/redeems/rules", body).await
    }

    /// Starts Twitch sign-in with the streamer's own app; the code to confirm comes in the
    /// next snapshot.
    pub async fn connect_twitch(self, client_id: String) -> Result<(), ApiError> {
        let body = json!({ "client_id": client_id });
        self.post::<Value>("/api/redeems/twitch", body)
            .await
            .map(|_| ())
    }

    /// Asks a SyrnykCast site to let FluxTuber in; it is approved in its creator panel.
    pub async fn connect_syrnykcast(self, url: String) -> Result<(), ApiError> {
        let body = json!({ "url": url });
        self.post::<Value>("/api/redeems/syrnykcast", body)
            .await
            .map(|_| ())
    }

    /// Stops and forgets the Twitch link.
    pub async fn disconnect_twitch(self) -> Result<(), ApiError> {
        let url = format!("{}/api/redeems/twitch", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Stops and forgets the SyrnykCast link.
    pub async fn disconnect_syrnykcast(self) -> Result<(), ApiError> {
        let url = format!("{}/api/redeems/syrnykcast", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }
}
