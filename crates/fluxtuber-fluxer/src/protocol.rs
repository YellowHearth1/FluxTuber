//! The parts of the Fluxer Gateway protocol the bot uses.
//!
//! Facts from Fluxer's own documentation (`fluxer_docs/src/content/docs/gateway/`, read
//! 2026-12-17): JSON frames `{op, d, s, t}`, Hello carries `heartbeat_interval`, Identify sends
//! the raw bot token with no `Bot ` prefix, Voice State Update (op 4) joins or leaves voice, and
//! the answer is a `VOICE_SERVER_UPDATE` dispatch with a LiveKit `endpoint` and `token`, or a
//! Gateway Error (op 12) with a refusal code.

use serde::Deserialize;
use serde_json::{Value, json};

/// Gateway API version; any other value closes with 4012.
pub const API_VERSION: u8 = 1;

/// Opcodes the bot sends or understands. Unknown server opcodes are ignored, as the
/// documentation asks.
pub mod op {
    /// Server to client: an event with a name and a sequence number.
    pub const DISPATCH: u8 = 0;
    /// Both ways: keep the connection alive.
    pub const HEARTBEAT: u8 = 1;
    /// Client to server: start a session.
    pub const IDENTIFY: u8 = 2;
    /// Client to server: join, move or leave voice.
    pub const VOICE_STATE_UPDATE: u8 = 4;
    /// Client to server: continue a session after a dropped connection.
    pub const RESUME: u8 = 6;
    /// Server to client: reconnect and resume.
    pub const RECONNECT: u8 = 7;
    /// Server to client: the session is gone, identify again.
    pub const INVALID_SESSION: u8 = 9;
    /// Server to client: first frame, with the heartbeat interval.
    pub const HELLO: u8 = 10;
    /// Server to client: a heartbeat was accepted.
    pub const HEARTBEAT_ACK: u8 = 11;
    /// Server to client: a voice join or update was refused.
    pub const GATEWAY_ERROR: u8 = 12;
}

/// Close codes that need more than "reconnect and try again".
pub mod close {
    /// The token is invalid, or does not own the session being resumed.
    pub const AUTHENTICATION_FAILED: u16 = 4004;
    /// More than 2,500 guilds on one bot session.
    pub const SHARDING_REQUIRED: u16 = 4011;
    /// Wrong `v` connection parameter.
    pub const INVALID_API_VERSION: u16 = 4012;
}

/// Dispatch events that a PNGTuber overlay never needs. A bot gets every message in every
/// channel it can see, so leaving these out saves a lot of traffic in a busy community.
pub const IGNORED_EVENTS: &[&str] = &[
    "MESSAGE_CREATE",
    "MESSAGE_UPDATE",
    "MESSAGE_DELETE",
    "MESSAGE_DELETE_BULK",
    "MESSAGE_REACTION_ADD",
    "MESSAGE_REACTION_REMOVE",
    "MESSAGE_REACTION_REMOVE_ALL",
    "MESSAGE_REACTION_REMOVE_EMOJI",
    "TYPING_START",
    "PRESENCE_UPDATE",
];

/// One frame as it arrives.
#[derive(Debug, Clone, Deserialize)]
pub struct Frame {
    /// Opcode.
    pub op: u8,
    /// Payload; null or missing for some opcodes.
    #[serde(default)]
    pub d: Value,
    /// Sequence number of a dispatch.
    #[serde(default)]
    pub s: Option<u64>,
    /// Event name of a dispatch.
    #[serde(default)]
    pub t: Option<String>,
}

/// Payload of Hello.
#[derive(Debug, Clone, Deserialize)]
pub struct Hello {
    /// Milliseconds between heartbeats.
    pub heartbeat_interval: u64,
}

/// A user as it appears inside other objects. Bots often get only the id.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct User {
    /// Snowflake.
    pub id: String,
    /// Account name.
    #[serde(default)]
    pub username: Option<String>,
    /// Display name chosen by the person.
    #[serde(default)]
    pub global_name: Option<String>,
    /// Profile picture hash; `a_` in front means it is animated.
    #[serde(default)]
    pub avatar: Option<String>,
    /// A bot account.
    #[serde(default)]
    pub bot: bool,
}

/// The parts of Ready the bot needs.
#[derive(Debug, Clone, Deserialize)]
pub struct Ready {
    /// For Resume.
    pub session_id: String,
    /// The bot's own account.
    pub user: User,
}

/// A guild member, as far as the bot needs it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Member {
    /// The account; may hold only the id.
    #[serde(default)]
    pub user: Option<User>,
    /// Name in this community.
    #[serde(default)]
    pub nick: Option<String>,
    /// Profile picture for this community only, when the person set one.
    #[serde(default)]
    pub avatar: Option<String>,
}

impl Member {
    /// The best name to show, when the gateway sent one.
    pub fn display_name(&self) -> Option<String> {
        let user = self.user.as_ref();
        [
            self.nick.as_deref(),
            user.and_then(|u| u.global_name.as_deref()),
            user.and_then(|u| u.username.as_deref()),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .map(str::to_owned)
    }
}

/// A participant's voice state.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct VoiceState {
    /// Guild of the voice channel; null in a direct call.
    #[serde(default)]
    pub guild_id: Option<String>,
    /// Voice channel; null when the participant left.
    #[serde(default)]
    pub channel_id: Option<String>,
    /// Participant.
    #[serde(default)]
    pub user_id: Option<String>,
    /// One person can have several voice connections; each has its own id.
    #[serde(default)]
    pub connection_id: Option<String>,
    /// Gateway session that owns the connection.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Member object, with a name when the gateway sends one.
    #[serde(default)]
    pub member: Option<Member>,
    /// Only goes up for the same participant.
    #[serde(default)]
    pub version: u64,
    /// The participant muted their microphone.
    #[serde(default)]
    pub self_mute: bool,
    /// The participant turned their sound off (which also mutes them).
    #[serde(default)]
    pub self_deaf: bool,
    /// A moderator muted the participant.
    #[serde(default)]
    pub mute: bool,
    /// A moderator turned the participant's sound off.
    #[serde(default)]
    pub deaf: bool,
}

/// Size Fluxer's media server is asked for; one of the sizes it serves.
pub const PICTURE_SIZE: u32 = 320;

/// A picture hash as it may go into a path: letters and digits only. The `a_` of animated
/// pictures is dropped, which asks for the still picture, as the Fluxer app does.
fn picture_hash(value: &str) -> Option<&str> {
    let hash = value.strip_prefix("a_").unwrap_or(value);
    (!hash.is_empty() && hash.len() <= 64 && hash.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(hash)
}

fn snowflake(value: &str) -> Option<&str> {
    (!value.is_empty() && value.len() <= 20 && value.bytes().all(|b| b.is_ascii_digit()))
        .then_some(value)
}

impl VoiceState {
    /// Path of the person's profile picture on the instance's media server, with the size,
    /// read the way the Fluxer app builds it. The community picture wins over the account one.
    pub fn picture_path(&self) -> Option<String> {
        let user = snowflake(self.user_id.as_deref()?)?;
        let member = self.member.as_ref()?;
        let size = PICTURE_SIZE;
        let own = member.avatar.as_deref().and_then(picture_hash);
        if let (Some(hash), Some(guild)) = (own, self.guild_id.as_deref().and_then(snowflake)) {
            return Some(format!(
                "guilds/{guild}/users/{user}/avatars/{hash}.webp?size={size}"
            ));
        }
        let hash = picture_hash(member.user.as_ref()?.avatar.as_deref()?)?;
        Some(format!("avatars/{user}/{hash}.webp?size={size}"))
    }

    /// Others cannot hear this connection.
    pub fn is_muted(&self) -> bool {
        self.self_mute || self.mute || self.is_deafened()
    }

    /// This connection hears nothing.
    pub fn is_deafened(&self) -> bool {
        self.self_deaf || self.deaf
    }
}

/// A channel as it appears in Guild Create.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Channel {
    /// Snowflake.
    pub id: String,
    /// Channel name.
    #[serde(default)]
    pub name: Option<String>,
}

/// The guild record inside Guild Create.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GuildProperties {
    /// Community name.
    #[serde(default)]
    pub name: Option<String>,
}

/// The parts of Guild Create (and Guild Sync) the bot needs.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GuildCreate {
    /// Snowflake.
    pub id: String,
    /// Set while the guild is not available.
    #[serde(default)]
    pub unavailable: bool,
    /// Guild record.
    #[serde(default)]
    pub properties: Option<GuildProperties>,
    /// Channels the bot can view.
    #[serde(default)]
    pub channels: Vec<Channel>,
    /// Voice states in channels the bot can view.
    #[serde(default)]
    pub voice_states: Vec<VoiceState>,
}

/// A voice grant for the bot's own connection.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct VoiceServerUpdate {
    /// LiveKit access token; missing on a peer-to-peer grant.
    #[serde(default)]
    pub token: Option<String>,
    /// LiveKit `ws://` or `wss://` address; missing on a peer-to-peer grant.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// The connection the grant is for.
    pub connection_id: String,
    /// The channel the grant is for.
    pub channel_id: String,
    /// The guild of the channel.
    #[serde(default)]
    pub guild_id: Option<String>,
    /// Present when the channel's call media is end-to-end encrypted.
    #[serde(default)]
    pub e2ee_key: Option<String>,
}

/// A refused voice join.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct GatewayError {
    /// Refusal code such as `VOICE_PERMISSION_DENIED`.
    #[serde(default)]
    pub code: String,
}

/// Identify: a new session for the bot.
pub fn identify(token: &str) -> Value {
    json!({
        "op": op::IDENTIFY,
        "d": {
            "token": token,
            "properties": {
                "os": std::env::consts::OS,
                "browser": "FluxTuber",
                "device": "FluxTuber",
            },
            "ignored_events": IGNORED_EVENTS,
        }
    })
}

/// Resume: continue a session after a dropped connection.
pub fn resume(token: &str, session_id: &str, seq: u64) -> Value {
    json!({
        "op": op::RESUME,
        "d": { "token": token, "session_id": session_id, "seq": seq }
    })
}

/// Heartbeat with the last sequence number seen.
pub fn heartbeat(seq: Option<u64>) -> Value {
    json!({ "op": op::HEARTBEAT, "d": seq })
}

/// Joins `channel_id`, or moves the given connection there. The bot is muted: it only listens
/// for who is speaking and never sends sound.
pub fn join_voice(guild_id: &str, channel_id: &str, connection_id: Option<&str>) -> Value {
    let mut d = json!({
        "guild_id": guild_id,
        "channel_id": channel_id,
        "self_mute": true,
        "self_deaf": false,
        "self_video": false,
        "self_stream": false,
    });
    if let Some(connection_id) = connection_id {
        d["connection_id"] = json!(connection_id);
    }
    json!({ "op": op::VOICE_STATE_UPDATE, "d": d })
}

/// Leaves one voice connection.
pub fn leave_voice(guild_id: &str, connection_id: &str) -> Value {
    json!({
        "op": op::VOICE_STATE_UPDATE,
        "d": { "guild_id": guild_id, "channel_id": null, "connection_id": connection_id }
    })
}

/// Checks a bot token typed or pasted by the streamer and drops a `Bot ` prefix that other
/// platforms use, since Fluxer wants the raw token.
pub fn clean_token(token: &str) -> Option<String> {
    let token = token.trim();
    let token = token
        .strip_prefix("Bot ")
        .or_else(|| token.strip_prefix("bot "))
        .unwrap_or(token)
        .trim();
    let ok = !token.is_empty() && token.len() <= 256 && token.chars().all(|c| c.is_ascii_graphic());
    ok.then(|| token.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_sent_raw() {
        assert_eq!(clean_token("  Bot abc.def  ").as_deref(), Some("abc.def"));
        assert_eq!(clean_token("abc.def").as_deref(), Some("abc.def"));
        assert_eq!(clean_token(""), None);
        assert_eq!(clean_token("has space"), None);
        assert_eq!(clean_token(&"x".repeat(257)), None);
        let frame = identify("abc");
        assert_eq!(frame["d"]["token"], "abc");
        assert_eq!(frame["op"], 2);
    }

    #[test]
    fn voice_commands_have_the_documented_shape() {
        let join = join_voice("1", "2", None);
        assert_eq!(join["op"], 4);
        assert_eq!(join["d"]["self_mute"], true);
        assert!(join["d"].get("connection_id").is_none());
        let moved = join_voice("1", "3", Some("c"));
        assert_eq!(moved["d"]["connection_id"], "c");
        let leave = leave_voice("1", "c");
        assert!(leave["d"]["channel_id"].is_null());
    }

    #[test]
    fn picture_paths_follow_the_fluxer_app() {
        let mut state: VoiceState = serde_json::from_value(serde_json::json!({
            "guild_id": "1", "user_id": "100",
            "member": {"user": {"id": "100", "avatar": "a_ab12"}}
        }))
        .expect("state");
        assert_eq!(
            state.picture_path().as_deref(),
            Some("avatars/100/ab12.webp?size=320")
        );
        if let Some(m) = state.member.as_mut() {
            m.avatar = Some("cd34".into());
        }
        assert_eq!(
            state.picture_path().as_deref(),
            Some("guilds/1/users/100/avatars/cd34.webp?size=320")
        );
        if let Some(m) = state.member.as_mut() {
            m.avatar = Some("../x".into());
            m.user = None;
        }
        assert_eq!(state.picture_path(), None, "odd hashes never reach a path");
    }

    #[test]
    fn member_name_prefers_nick() {
        let member: Member = serde_json::from_value(json!({
            "nick": "Сирник",
            "user": {"id": "1", "username": "syrnyk", "global_name": "Syrnyk"}
        }))
        .expect("member");
        assert_eq!(member.display_name().as_deref(), Some("Сирник"));
        let bare: Member = serde_json::from_value(json!({"user": {"id": "1"}})).expect("bare");
        assert_eq!(bare.display_name(), None);
    }
}
