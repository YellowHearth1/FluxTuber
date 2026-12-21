//! The `fluxtuber` program's local API, as the window sees it. Only the fields the window shows
//! are read; the server's own types stay in the server.

use std::collections::BTreeMap;
use std::time::Duration;

use fluxtuber_format::ChromaKey;
use fluxtuber_redeems::{EffectId, Rule, Source};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::prefs::ObsOptions;

/// Content type the server wants for an avatar file to import.
const IMPORT_CONTENT_TYPE: &str = "application/x-fluxtuber-import";
/// Largest file the window sends for import; the server checks again.
pub const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;

/// What went wrong, as a short code the pages translate, plus the server's own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// `offline`, `bad_token`, `bad_fluxer_id`, ...
    pub code: String,
    /// Detail for the "manual" view.
    pub detail: String,
}

impl ApiError {
    fn offline(detail: impl ToString) -> Self {
        Self {
            code: "offline".into(),
            detail: detail.to_string(),
        }
    }
}

/// State of a link to an outside service (Fluxer, Twitch, SyrnykCast).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Link {
    /// Not set up.
    #[default]
    Off,
    /// Waiting for approval on the platform.
    Pairing {
        /// Code to compare.
        code: String,
        /// Page where the streamer approves FluxTuber.
        #[serde(default)]
        approve_url: String,
    },
    /// Connecting.
    Connecting,
    /// Working.
    Connected {
        /// Account or site name.
        #[serde(default)]
        name: Option<String>,
    },
    /// The streamer has to act.
    NeedsSetup {
        /// Reason code.
        reason: String,
    },
}

/// A person on the stream roster.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Participant {
    /// Fluxer ID.
    pub fluxer_user_id: String,
    /// Name shown in lists.
    pub display_name: String,
    /// Avatar id.
    pub avatar: String,
    /// Shown on stream.
    pub visible: bool,
}

/// An avatar in the library.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Avatar {
    /// Library id.
    pub id: String,
    /// Name from the file.
    pub name: String,
    /// `frames` or `rig`.
    pub kind: String,
    /// Built into the program.
    pub builtin: bool,
    /// Background removal, when it is on.
    #[serde(default)]
    pub chroma_key: Option<ChromaKey>,
    /// Names of the avatar's own costumes.
    #[serde(default)]
    pub costumes: Vec<String>,
    /// Expressions the streamer can switch.
    #[serde(default)]
    pub expressions: Vec<Look>,
    /// Toggles the streamer can switch.
    #[serde(default)]
    pub toggles: Vec<ToggleLook>,
}

/// What the server says after an import: the new avatar and what it changed or left out.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Imported {
    #[serde(default)]
    pub warnings: Vec<ImportWarning>,
    /// The drawn parts the server found, for the report after an import.
    #[serde(default)]
    pub parts: Vec<FoundPart>,
}

/// One drawn part of an imported avatar: its name, the role guessed from it, whether it sways.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FoundPart {
    pub name: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub sways: bool,
}

/// One change the importer made, with the names it concerns.
#[derive(Debug, Clone, Deserialize)]
pub struct ImportWarning {
    pub code: String,
    #[serde(default)]
    pub detail: String,
}

/// Someone in a voice channel the bot can see.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Person {
    /// Fluxer ID.
    pub fluxer_user_id: String,
    /// Name in that community.
    #[serde(default)]
    pub name: Option<String>,
    /// Voice channel name.
    #[serde(default)]
    pub channel_name: Option<String>,
    /// Community name.
    #[serde(default)]
    pub guild_name: Option<String>,
}

/// The bot as the server reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Bot {
    /// Gateway link.
    #[serde(default)]
    pub link: Link,
    /// The channel of the followed person.
    #[serde(default)]
    pub target_channel_name: Option<String>,
    /// Somebody is followed and is in voice.
    #[serde(default)]
    pub target: Option<Value>,
    /// The bot sits in that channel.
    #[serde(default)]
    pub joined: bool,
    /// Everyone in voice the bot sees.
    #[serde(default)]
    pub people: Vec<Person>,
    /// Why Fluxer refused the last join.
    #[serde(default)]
    pub refused: Option<String>,
}

/// Fluxer settings and the bot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Fluxer {
    /// A bot token is saved.
    pub has_token: bool,
    /// Instance address typed in "manual".
    #[serde(default)]
    pub instance: Option<String>,
    /// Gateway address typed in "manual".
    #[serde(default)]
    pub gateway_url: Option<String>,
    /// Fluxer ID the bot follows.
    #[serde(default)]
    pub follow: Option<String>,
    /// Key that lets the OBS page listen to voice.
    pub voice_key: String,
    /// Page that adds the bot to a community.
    #[serde(default)]
    pub invite_url: Option<String>,
    /// The bot.
    #[serde(default)]
    pub bot: Bot,
    /// An OBS page listens to voice now.
    #[serde(default)]
    pub listening: bool,
}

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
        /// `duplicate`, `no_rule`, `cooldown`, `too_many` or `no_target`.
        reason: String,
    },
}

/// "Start when I log in".
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Autostart {
    /// The switch can be used here.
    pub available: bool,
    /// Its state, when available.
    #[serde(default)]
    pub status: Option<AutostartStatus>,
}

/// State of the autostart file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct AutostartStatus {
    /// It is on.
    pub on: bool,
    /// It points at this program with these options.
    pub current: bool,
}

/// Everything the window shows, read in one go.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Program version.
    pub version: String,
    /// Stream roster.
    pub participants: Vec<Participant>,
    /// Avatars.
    pub avatars: Vec<Avatar>,
    /// Fluxer and the bot.
    pub fluxer: Fluxer,
    /// Viewer rewards.
    pub rewards: Rewards,
    /// Autostart switch.
    pub autostart: Autostart,
    /// Expressions and toggles switched away from the avatar as drawn, by Fluxer ID.
    pub moods: std::collections::BTreeMap<String, Mood>,
}

/// Talks to one server. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Client {
    base: String,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct Health {
    version: String,
}

#[derive(Deserialize)]
struct StateReply {
    participants: Vec<Participant>,
    #[serde(default)]
    moods: std::collections::BTreeMap<String, Mood>,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: String,
    #[serde(default)]
    message: String,
}

impl Client {
    /// A client for the server at `base` (`http://127.0.0.1:7878`).
    pub fn new(base: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .no_proxy()
            .build()
            .unwrap_or_default();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            http,
        }
    }

    /// The server's address.
    pub fn base(&self) -> &str {
        &self.base
    }

    /// The overlay socket address.
    pub fn events_url(&self) -> String {
        let rest = self
            .base
            .strip_prefix("https://")
            .map(|r| format!("wss://{r}"))
            .or_else(|| {
                self.base
                    .strip_prefix("http://")
                    .map(|r| format!("ws://{r}"))
            })
            .unwrap_or_else(|| self.base.clone());
        format!("{rest}/ws")
    }

    /// The OBS link with the voice key and the chosen options.
    pub fn obs_url(&self, voice_key: &str, options: ObsOptions) -> String {
        let mut query = Vec::new();
        if !voice_key.is_empty() {
            query.push(format!("voice={voice_key}"));
        }
        if options.everyone {
            query.push("all=1".to_owned());
        }
        if options.marks {
            query.push("marks=1".to_owned());
        }
        if options.no_pictures {
            query.push("pictures=0".to_owned());
        }
        if options.no_sound {
            query.push("sound=0".to_owned());
        } else if let Some(pct) = options.volume_pct.filter(|p| *p < 100) {
            query.push(format!("volume={:.2}", f32::from(pct) / 100.0));
        }
        if options.labels {
            query.push("labels=1".to_owned());
        }
        if let Some(ms) = options.fade.ms() {
            query.push(format!("fade={ms}"));
        }
        if let Some(align) = options.align.query() {
            query.push(format!("align={align}"));
        }
        if query.is_empty() {
            format!("{}/overlay", self.base)
        } else {
            format!("{}/overlay?{}", self.base, query.join("&"))
        }
    }

    async fn reply<T: for<'de> Deserialize<'de>>(
        result: reqwest::Result<reqwest::Response>,
    ) -> Result<T, ApiError> {
        let reply = result.map_err(ApiError::offline)?;
        if reply.status().is_success() {
            return reply.json().await.map_err(|e| ApiError {
                code: "protocol".into(),
                detail: e.to_string(),
            });
        }
        let status = reply.status();
        match reply.json::<ErrorReply>().await {
            Ok(e) => Err(ApiError {
                code: e.error,
                detail: e.message,
            }),
            Err(_) => Err(ApiError {
                code: "protocol".into(),
                detail: format!("HTTP {status}"),
            }),
        }
    }

    async fn get<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T, ApiError> {
        Self::reply(self.http.get(format!("{}{path}", self.base)).send().await).await
    }

    async fn put<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<T, ApiError> {
        let request = self.http.put(format!("{}{path}", self.base)).json(&body);
        Self::reply(request.send().await).await
    }

    async fn post<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: Value,
    ) -> Result<T, ApiError> {
        let request = self.http.post(format!("{}{path}", self.base)).json(&body);
        Self::reply(request.send().await).await
    }

    async fn no_content(result: reqwest::Result<reqwest::Response>) -> Result<(), ApiError> {
        let reply = result.map_err(ApiError::offline)?;
        if reply.status().is_success() {
            return Ok(());
        }
        Self::reply::<Value>(Ok(reply)).await.map(|_| ())
    }

    /// Whether the server answers, and its version.
    pub async fn health(&self) -> Result<String, ApiError> {
        self.get::<Health>("/api/health").await.map(|h| h.version)
    }

    /// Reads everything the window shows.
    pub async fn snapshot(self) -> Result<Snapshot, ApiError> {
        let version = self.health().await?;
        let (state, avatars, fluxer, rewards, autostart) = futures_util::join!(
            self.get::<StateReply>("/api/state"),
            self.get::<Vec<Avatar>>("/api/avatars"),
            self.get::<Fluxer>("/api/fluxer"),
            self.get::<Rewards>("/api/redeems"),
            self.get::<Autostart>("/api/autostart"),
        );
        let state = state?;
        Ok(Snapshot {
            version,
            participants: state.participants,
            moods: state.moods,
            avatars: avatars?,
            fluxer: fluxer?,
            rewards: rewards?,
            autostart: autostart.unwrap_or_default(),
        })
    }

    /// Saves the bot token. The token goes only to the local server.
    pub async fn set_token(self, token: String) -> Result<(), ApiError> {
        self.put::<Value>("/api/fluxer/token", json!({ "token": token }))
            .await
            .map(|_| ())
    }

    /// Forgets the bot token.
    pub async fn forget_token(self) -> Result<(), ApiError> {
        let request = self.http.delete(format!("{}/api/fluxer/token", self.base));
        Self::reply::<Value>(request.send().await).await.map(|_| ())
    }

    /// Sets where the bot connects; empty strings mean the official instance.
    pub async fn set_address(self, instance: String, gateway_url: String) -> Result<(), ApiError> {
        let body = json!({ "instance": instance, "gateway_url": gateway_url });
        self.put::<Value>("/api/fluxer/address", body)
            .await
            .map(|_| ())
    }

    /// Chooses whom the bot follows into voice.
    pub async fn set_follow(self, fluxer_user_id: Option<String>) -> Result<(), ApiError> {
        let body = json!({ "fluxer_user_id": fluxer_user_id });
        self.put::<Value>("/api/fluxer/follow", body)
            .await
            .map(|_| ())
    }

    /// Adds or changes a person on the roster.
    pub async fn put_participant(self, person: Participant) -> Result<(), ApiError> {
        let body = json!({
            "display_name": person.display_name,
            "avatar": person.avatar,
            "visible": person.visible,
        });
        let url = format!("{}/api/participants/{}", self.base, person.fluxer_user_id);
        Self::no_content(self.http.put(url).json(&body).send().await).await
    }

    /// Takes a person off the roster.
    pub async fn delete_participant(self, fluxer_user_id: String) -> Result<(), ApiError> {
        let url = format!("{}/api/participants/{fluxer_user_id}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Imports an avatar file (`.fluxtuber`, `.pngRemix`, a Krita `.kra`, an OpenRaster `.ora`, a layered `.psd`, RahiTuber `.xml`
    /// or a zip).
    /// `name` is used when the file carries no avatar name of its own, as with `.ora`.
    pub async fn import(self, bytes: Vec<u8>, name: String) -> Result<Imported, ApiError> {
        let request = self
            .http
            .post(format!("{}/api/import", self.base))
            .query(&[("name", name)])
            .header(reqwest::header::CONTENT_TYPE, IMPORT_CONTENT_TYPE)
            .body(bytes);
        Self::reply::<Imported>(request.send().await).await
    }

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

    /// Switches background removal on for an avatar, or off with `None`.
    pub async fn set_chroma_key(self, id: String, key: Option<ChromaKey>) -> Result<(), ApiError> {
        let url = format!("{}/api/avatars/{id}/chroma-key", self.base);
        Self::no_content(self.http.put(url).json(&key).send().await).await
    }

    /// Stops every effect on stream at once.
    pub async fn stop_effects(self) -> Result<(), ApiError> {
        let url = format!("{}/api/effects/stop", self.base);
        Self::no_content(self.http.post(url).send().await).await
    }

    /// Switches "start when I log in".
    pub async fn set_autostart(self, on: bool) -> Result<(), ApiError> {
        self.put::<Value>("/api/autostart", json!({ "on": on }))
            .await
            .map(|_| ())
    }
}

mod avatars;
mod effects;
mod moods;

pub use effects::{CostumeChoice, EffectSummary, Force};
pub use moods::{Look, Mood, ToggleLook, commands as mood_commands};

#[cfg(test)]
mod tests;
