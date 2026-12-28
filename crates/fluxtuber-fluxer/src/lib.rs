//! FluxTuber's Fluxer bot.
//!
//! Fluxer has no local interface for other programs and its OAuth scopes give no access to
//! voice (checked in Fluxer's source and documentation, 2026-12-17), so FluxTuber learns who is
//! talking the way any voice client does: a bot account joins the streamer's voice channel,
//! muted, and listens. This crate does the Gateway half: it follows the streamer from channel
//! to channel and receives the LiveKit grant. The overlay in OBS does the LiveKit half with the
//! official `livekit-client` script: it subscribes to the room, never plays a sound, and
//! reports LiveKit's active-speaker changes back to the server.

pub mod discovery;
pub mod gateway;
pub mod identity;
pub mod members;
pub mod oauth;
pub mod protocol;
pub mod tracker;

pub use fluxtuber_link::LinkState;
pub use tracker::{Community, Person, Place};

use serde::Serialize;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

/// How the bot reaches Fluxer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotConfig {
    /// Instance address, for discovery. Ignored when `gateway_url` is set.
    pub instance: String,
    /// Gateway address typed by hand, for instances whose discovery does not work.
    pub gateway_url: Option<String>,
    /// Raw bot token.
    pub token: String,
}

/// What the server can ask of a running bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotCommand {
    /// Follow this person into voice; `None` leaves voice.
    Follow(Option<String>),
    /// Leave and join again for a fresh LiveKit grant, after the overlay lost its connection.
    Regrant,
}

/// A LiveKit grant for the bot's voice connection. It lets the holder listen to the channel,
/// so it goes only to the overlay that holds the voice key, never to the control page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Grant {
    /// LiveKit `ws://` or `wss://` address.
    pub endpoint: String,
    /// LiveKit access token.
    pub token: String,
    /// The bot's voice connection.
    pub connection_id: String,
    /// Guild of the channel.
    pub guild_id: Option<String>,
    /// Channel of the grant.
    pub channel_id: String,
    /// The channel's media is end-to-end encrypted. Who speaks is still known (LiveKit reads
    /// audio levels from packet headers), but nothing else about the sound.
    pub encrypted: bool,
}

/// Everything the control page and the overlay need to know about the bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoiceView {
    /// Connection to the Gateway.
    pub link: LinkState,
    /// The bot's own Fluxer ID; LiveKit lists it among the participants too.
    pub bot_user_id: Option<String>,
    /// The person the bot follows.
    pub follow: Option<String>,
    /// Where that person is now.
    pub target: Option<Place>,
    /// Name of that channel, when known.
    pub target_channel_name: Option<String>,
    /// The bot is in that channel.
    pub joined: bool,
    /// Voice grant; never serialized for the control page.
    #[serde(skip)]
    pub grant: Option<Grant>,
    /// Everyone in voice the bot can see.
    pub people: Vec<Person>,
    /// The communities the bot is in, by name.
    pub communities: Vec<Community>,
    /// Why Fluxer refused the last join, while that still holds the bot back.
    pub refused: Option<String>,
    /// The instance's web app address, from discovery.
    pub webapp: Option<String>,
    /// Where the instance serves profile pictures, from discovery.
    pub media: Option<String>,
    /// The last try did not reach Fluxer at all (no answer, no gateway): the bot keeps trying
    /// by itself, and the stream goes on meanwhile.
    pub unreachable: bool,
}

impl Default for VoiceView {
    fn default() -> Self {
        Self {
            link: LinkState::Off,
            bot_user_id: None,
            follow: None,
            target: None,
            target_channel_name: None,
            joined: false,
            grant: None,
            people: Vec::new(),
            communities: Vec::new(),
            refused: None,
            webapp: None,
            media: None,
            unreachable: false,
        }
    }
}

/// A running bot.
#[derive(Debug)]
pub struct Bot {
    /// Commands for the bot.
    pub commands: mpsc::Sender<BotCommand>,
    /// The bot's task; abort it to stop the bot at once.
    pub task: JoinHandle<()>,
}

/// Starts the bot. Its state goes to `view`; it stops when the returned [`Bot`] is dropped
/// (its command channel closes) or its task is aborted.
pub fn start(config: BotConfig, follow: Option<String>, view: watch::Sender<VoiceView>) -> Bot {
    let (commands, receiver) = mpsc::channel(16);
    let task = tokio::spawn(gateway::run(config, follow, receiver, view));
    Bot { commands, task }
}
