//! The `fluxtuber` program's local API, as the window sees it. Only the fields the window shows
//! are read; the server's own types stay in the server.

use std::time::Duration;

use fluxtuber_format::ChromaKey;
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
    /// Avatars to switch between in turn, with the one worn among them; empty for none.
    #[serde(default)]
    pub wardrobe: Vec<String>,
    /// Where their talking comes from.
    #[serde(default)]
    pub voice: VoiceFrom,
}

/// Which source a person's avatar follows (docs/instance-voice/DESIGN.md §3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFrom {
    /// Their own microphone while it is connected, otherwise Fluxer voice.
    #[default]
    Auto,
    /// Only their own microphone.
    Mic,
    /// Only Fluxer voice.
    Fluxer,
    /// Either one.
    Any,
}

impl VoiceFrom {
    /// Every choice, in the order the list shows them.
    pub const ALL: [VoiceFrom; 4] = [Self::Auto, Self::Mic, Self::Fluxer, Self::Any];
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
    /// Canvas size in pixels; missing from older servers.
    #[serde(default)]
    pub canvas: Option<fluxtuber_format::manifest::Canvas>,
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
    /// The new avatar's canvas; missing from older servers.
    #[serde(default)]
    pub canvas: Option<fluxtuber_format::manifest::Canvas>,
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
    /// Microphone pages open now.
    pub mic_pages: usize,
    /// Fluxer IDs of the people speaking when this was read.
    pub speaking: Vec<String>,
    /// The room for friends; empty on a server that has none.
    pub room: RoomView,
    /// The microphone inside the program; empty on an older server.
    pub local_mic: LocalMicView,
    /// This FluxTuber as a guest in a friend's room; off on an older server.
    pub member_link: JoinView,
    /// Collabs with other FluxTubers; empty on an older server.
    pub collab: CollabView,
    /// People linked rooms show on this stream now.
    pub linked_people: Vec<LinkedPerson>,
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
    participants: Vec<Listed>,
    #[serde(default)]
    moods: std::collections::BTreeMap<String, Mood>,
    #[serde(default)]
    mic_pages: usize,
    #[serde(default)]
    speaking: Vec<String>,
}

/// A person on `/api/state`: this server's own, or from a linked room when `via` names it.
#[derive(Deserialize)]
struct Listed {
    #[serde(flatten)]
    person: Participant,
    #[serde(default)]
    via: Option<String>,
}

/// Someone a linked room shows on this stream; not on this server's own list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedPerson {
    pub display_name: String,
    /// The linked room's name.
    pub via: String,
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
        if let Some(gif) = options.gif.query() {
            query.push(format!("gif={gif}"));
        }
        if let Some(align) = options.align.query() {
            query.push(format!("align={align}"));
        }
        if let Some(room) = options.room.query() {
            query.push(format!("room={room}"));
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
        let (state, avatars, fluxer, rewards, autostart, room, local_mic, member_link, collab) = futures_util::join!(
            self.get::<StateReply>("/api/state"),
            self.get::<Vec<Avatar>>("/api/avatars"),
            self.get::<Fluxer>("/api/fluxer"),
            self.get::<Rewards>("/api/redeems"),
            self.get::<Autostart>("/api/autostart"),
            self.room(),
            self.clone().local_mic(),
            self.clone().member_link(),
            self.clone().collab(),
        );
        let state = state?;
        let (linked, own): (Vec<Listed>, Vec<Listed>) = state
            .participants
            .into_iter()
            .partition(|l| l.via.is_some());
        Ok(Snapshot {
            version,
            participants: own.into_iter().map(|l| l.person).collect(),
            linked_people: linked
                .into_iter()
                .map(|l| LinkedPerson {
                    display_name: l.person.display_name,
                    via: l.via.unwrap_or_default(),
                })
                .collect(),
            moods: state.moods,
            mic_pages: state.mic_pages,
            speaking: state.speaking,
            avatars: avatars?,
            fluxer: fluxer?,
            rewards: rewards?,
            autostart: autostart.unwrap_or_default(),
            room: room.unwrap_or_default(),
            local_mic: local_mic.unwrap_or_default(),
            member_link: member_link.unwrap_or_default(),
            collab: collab.unwrap_or_default(),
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
            "wardrobe": person.wardrobe,
            "voice": person.voice,
        });
        let url = format!("{}/api/participants/{}", self.base, person.fluxer_user_id);
        Self::no_content(self.http.put(url).json(&body).send().await).await
    }

    /// Takes a person off the roster.
    pub async fn delete_participant(self, fluxer_user_id: String) -> Result<(), ApiError> {
        let url = format!("{}/api/participants/{fluxer_user_id}", self.base);
        Self::no_content(self.http.delete(url).send().await).await
    }

    /// Imports an avatar file (`.fluxtuber`, `.pngRemix`, a PNGTuber Plus `.save`, a Krita `.kra`, an OpenRaster `.ora`, a layered `.psd`, RahiTuber `.xml`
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
mod backup;
mod collab;
mod effects;
mod local_mic;
mod member_link;
mod moods;
mod rewards;
mod room;

pub use collab::{CollabView, LinkView, RoomLook};
pub use effects::{CostumeChoice, EffectSummary, Force};
pub use local_mic::{LocalMicSettings, LocalMicView};
pub use member_link::{JoinState, JoinView};
pub use moods::{CommandNames, Look, Mood, ToggleLook, commands as mood_commands};
pub use rewards::{Platform, RewardLog, RewardOutcome, Rewards};
pub use room::{
    DeviceView, Guest, InviteChoice, InviteView, PersonAction, Review, RoomSettings, RoomView,
};

#[cfg(test)]
mod tests;
