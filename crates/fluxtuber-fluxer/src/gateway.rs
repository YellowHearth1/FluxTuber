//! The bot's Gateway connection: heartbeats, resume, voice states and voice grants.

use std::time::Duration;

use fluxtuber_link::{Backoff, LinkError, LinkState};
use futures_util::{SinkExt, StreamExt};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, interval, interval_at, sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tracing::{debug, info, warn};

use crate::discovery::{check_gateway_url, connect_url, find_gateway};
use crate::protocol::{
    self, Frame, GatewayError, GuildCreate, Hello, Ready, VoiceServerUpdate, VoiceState, close, op,
};
use crate::tracker::{Action, Tracker};
use crate::{BotCommand, BotConfig, Grant, VoiceView};

/// Time allowed for the WebSocket to open and Hello to arrive.
const HELLO_TIMEOUT: Duration = Duration::from_secs(30);
/// How often waiting joins are checked again.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// Close code that keeps the session open for Resume.
const CLOSE_KEEP_SESSION: u16 = 4000;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Why one connection ended.
enum Ended {
    /// Try again after a wait.
    Retry,
    /// The streamer has to change something first (token, instance).
    Fatal(&'static str),
    /// FluxTuber dropped the bot.
    Stopped,
}

/// Everything that lives across reconnects.
struct Run {
    config: BotConfig,
    tracker: Tracker,
    /// Session id and last sequence, for Resume.
    session: Option<(String, u64)>,
    link: LinkState,
    grant: Option<Grant>,
    /// Web app address from discovery, for the "add the bot" link.
    webapp: Option<String>,
    /// Media address from discovery, for profile pictures.
    media: Option<String>,
    /// The last try did not reach Fluxer.
    unreachable: bool,
    view: watch::Sender<VoiceView>,
}

/// Runs the bot until `commands` closes or the streamer has to fix the setup.
pub async fn run(
    config: BotConfig,
    follow: Option<String>,
    mut commands: mpsc::Receiver<BotCommand>,
    view: watch::Sender<VoiceView>,
) {
    let mut tracker = Tracker::new();
    tracker.set_follow(follow);
    let mut run = Run {
        config,
        tracker,
        session: None,
        link: LinkState::Connecting,
        grant: None,
        webapp: None,
        media: None,
        unreachable: false,
        view,
    };
    let mut backoff = Backoff::default();
    loop {
        run.set_link(LinkState::Connecting);
        let ended = match run.gateway_address().await {
            Ok(url) => run.connection(&url, &mut commands, &mut backoff).await,
            Err(LinkError::BadAddress(reason)) => {
                warn!("Fluxer address is not usable: {reason}");
                Ended::Fatal("bad_address")
            }
            Err(e) => {
                warn!("Fluxer discovery failed: {e}");
                run.unreached();
                Ended::Retry
            }
        };
        match ended {
            Ended::Stopped => return,
            Ended::Fatal(reason) => {
                run.grant = None;
                run.set_link(LinkState::NeedsSetup {
                    reason: reason.into(),
                });
                return;
            }
            Ended::Retry => {}
        }
        let wait = backoff.next_wait();
        debug!("Fluxer gateway: reconnecting in {wait:?}");
        let deadline = sleep(wait);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                () = &mut deadline => break,
                command = commands.recv() => match command {
                    None => return,
                    Some(command) => run.command_offline(command),
                },
            }
        }
    }
}

fn parse<T: DeserializeOwned>(d: Value) -> Option<T> {
    match serde_json::from_value(d) {
        Ok(value) => Some(value),
        Err(e) => {
            debug!("Fluxer gateway: skipped a payload: {e}");
            None
        }
    }
}

impl Run {
    async fn gateway_address(&mut self) -> Result<String, LinkError> {
        let gateway = match &self.config.gateway_url {
            Some(url) => check_gateway_url(url)?,
            None => {
                let found = find_gateway(&self.config.instance).await?;
                self.webapp = found.webapp;
                self.media = found.media;
                found.gateway
            }
        };
        Ok(connect_url(&gateway))
    }

    /// Fluxer did not answer this time.
    fn unreached(&mut self) {
        self.unreachable = true;
        self.publish();
    }

    fn set_link(&mut self, link: LinkState) {
        self.link = link;
        self.publish();
    }

    /// Sends the current picture to whoever watches, if it changed.
    fn publish(&self) {
        let now = std::time::Instant::now();
        let target = self.tracker.target();
        let joined = target.is_some() && self.tracker.bot_place().map(|(p, _)| p) == target;
        let view = VoiceView {
            link: self.link.clone(),
            bot_user_id: self.tracker.bot_user_id().map(str::to_owned),
            follow: self.tracker.follow().map(str::to_owned),
            target_channel_name: target
                .as_ref()
                .and_then(|t| self.tracker.channel_name(&t.channel_id))
                .map(str::to_owned),
            target,
            joined,
            grant: self.grant.clone(),
            people: self.tracker.people(),
            communities: self.tracker.communities(),
            webapp: self.webapp.clone(),
            media: self.media.clone(),
            refused: self.tracker.refusal_code(now).map(str::to_owned),
            unreachable: self.unreachable,
        };
        self.view.send_if_modified(|current| {
            if *current == view {
                false
            } else {
                *current = view;
                true
            }
        });
    }

    fn command_offline(&mut self, command: BotCommand) {
        if let BotCommand::Follow(follow) = command {
            self.tracker.set_follow(follow);
            self.publish();
        }
    }

    async fn connection(
        &mut self,
        url: &str,
        commands: &mut mpsc::Receiver<BotCommand>,
        backoff: &mut Backoff,
    ) -> Ended {
        let mut socket = match timeout(HELLO_TIMEOUT, tokio_tungstenite::connect_async(url)).await {
            Ok(Ok((socket, _))) => socket,
            Ok(Err(e)) => {
                warn!("Fluxer gateway: cannot connect: {e}");
                self.unreached();
                return Ended::Retry;
            }
            Err(_) => {
                warn!("Fluxer gateway: connecting took too long");
                self.unreached();
                return Ended::Retry;
            }
        };
        let hello = match timeout(HELLO_TIMEOUT, next_frame(&mut socket)).await {
            Ok(Some(frame)) if frame.op == op::HELLO => parse::<Hello>(frame.d),
            _ => None,
        };
        let Some(hello) = hello else {
            warn!("Fluxer gateway: no Hello");
            self.unreached();
            return Ended::Retry;
        };
        // Fluxer answers: whatever happens next, it was reached.
        self.unreachable = false;
        let every = Duration::from_millis(hello.heartbeat_interval.max(1_000));
        let token = self.config.token.clone();
        let resuming = self.session.is_some();
        let first = match &self.session {
            Some((session_id, seq)) => protocol::resume(&token, session_id, *seq),
            None => protocol::identify(&token),
        };
        if send(&mut socket, &first).await.is_err() {
            return Ended::Retry;
        }
        let mut heartbeat = interval_at(Instant::now() + every, every);
        let mut check = interval(CHECK_EVERY);
        let mut awaiting_ack = false;
        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    if awaiting_ack {
                        warn!("Fluxer gateway: heartbeat not answered, reconnecting");
                        close_socket(&mut socket, CLOSE_KEEP_SESSION).await;
                        return Ended::Retry;
                    }
                    awaiting_ack = true;
                    if send(&mut socket, &protocol::heartbeat(self.seq())).await.is_err() {
                        return Ended::Retry;
                    }
                }
                _ = check.tick() => {
                    if self.act(&mut socket).await.is_err() {
                        return Ended::Retry;
                    }
                    self.publish();
                }
                command = commands.recv() => {
                    let Some(command) = command else {
                        close_socket(&mut socket, 1000).await;
                        return Ended::Stopped;
                    };
                    if self.command(command, &mut socket).await.is_err() {
                        return Ended::Retry;
                    }
                }
                incoming = socket.next() => {
                    let text = match incoming {
                        Some(Ok(Message::Text(text))) => text,
                        Some(Ok(Message::Close(frame))) => {
                            let code = frame.map(|f| u16::from(f.code)).unwrap_or(1005);
                            return self.closed(code, resuming);
                        }
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => {
                            warn!("Fluxer gateway: connection lost: {e}");
                            return Ended::Retry;
                        }
                        None => return Ended::Retry,
                    };
                    let Ok(frame) = serde_json::from_str::<Frame>(&text) else {
                        debug!("Fluxer gateway: skipped a frame that is not JSON");
                        continue;
                    };
                    match frame.op {
                        op::DISPATCH => {
                            if let Some(s) = frame.s
                                && let Some((_, seq)) = &mut self.session
                            {
                                *seq = (*seq).max(s);
                            }
                            self.dispatch(frame, backoff);
                            if self.act(&mut socket).await.is_err() {
                                return Ended::Retry;
                            }
                            self.publish();
                        }
                        op::HEARTBEAT => {
                            if send(&mut socket, &protocol::heartbeat(self.seq())).await.is_err() {
                                return Ended::Retry;
                            }
                        }
                        op::HEARTBEAT_ACK => awaiting_ack = false,
                        op::RECONNECT => {
                            close_socket(&mut socket, CLOSE_KEEP_SESSION).await;
                            return Ended::Retry;
                        }
                        op::INVALID_SESSION => {
                            self.session = None;
                            close_socket(&mut socket, CLOSE_KEEP_SESSION).await;
                            return Ended::Retry;
                        }
                        op::GATEWAY_ERROR => {
                            if let Some(error) = parse::<GatewayError>(frame.d) {
                                warn!("Fluxer refused the voice join: {}", error.code);
                                self.tracker.refused(&error.code, std::time::Instant::now());
                                self.publish();
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn seq(&self) -> Option<u64> {
        self.session.as_ref().map(|(_, seq)| *seq)
    }

    fn closed(&mut self, code: u16, resuming: bool) -> Ended {
        info!("Fluxer gateway closed with {code}");
        match code {
            close::AUTHENTICATION_FAILED if resuming => {
                self.session = None;
                Ended::Retry
            }
            close::AUTHENTICATION_FAILED => Ended::Fatal("bad_token"),
            close::SHARDING_REQUIRED => Ended::Fatal("too_many_communities"),
            close::INVALID_API_VERSION | 4001 | 4002 | 4010 => Ended::Fatal("protocol"),
            4007 => {
                self.session = None;
                Ended::Retry
            }
            _ => Ended::Retry,
        }
    }

    fn dispatch(&mut self, frame: Frame, backoff: &mut Backoff) {
        let Some(name) = frame.t.as_deref() else {
            return;
        };
        match name {
            "READY" => {
                if let Some(ready) = parse::<Ready>(frame.d) {
                    self.session = Some((ready.session_id.clone(), frame.s.unwrap_or(0)));
                    self.tracker.new_session(&ready.user.id, &ready.session_id);
                    self.grant = None;
                    backoff.reset();
                    self.link = LinkState::Connected {
                        name: ready.user.global_name.or(ready.user.username),
                    };
                    info!("Fluxer bot signed in");
                }
            }
            "RESUMED" => {
                backoff.reset();
                if !matches!(self.link, LinkState::Connected { .. }) {
                    self.link = LinkState::Connected { name: None };
                }
            }
            "GUILD_CREATE" | "GUILD_SYNC" => {
                if let Some(guild) = parse::<GuildCreate>(frame.d) {
                    self.tracker.guild(guild);
                }
            }
            "GUILD_DELETE" => {
                if let Some(id) = frame.d.get("id").and_then(Value::as_str) {
                    self.tracker.guild_gone(id);
                }
            }
            "VOICE_STATE_UPDATE" => {
                if let Some(state) = parse::<VoiceState>(frame.d) {
                    self.own_state_changed(&state);
                    self.tracker.voice_state(state);
                }
            }
            "VOICE_SERVER_UPDATE" => {
                if let Some(update) = parse::<VoiceServerUpdate>(frame.d) {
                    self.grant_arrived(update);
                }
            }
            _ => {}
        }
    }

    /// Drops the grant when the bot's own connection leaves.
    fn own_state_changed(&mut self, state: &VoiceState) {
        let mine =
            state.user_id.is_some() && state.user_id.as_deref() == self.tracker.bot_user_id();
        if mine
            && state.channel_id.is_none()
            && self
                .grant
                .as_ref()
                .is_some_and(|g| Some(&g.connection_id) == state.connection_id.as_ref())
        {
            self.grant = None;
        }
    }

    fn grant_arrived(&mut self, update: VoiceServerUpdate) {
        match (update.endpoint, update.token) {
            (Some(endpoint), Some(token)) => {
                info!("Fluxer voice grant received");
                self.grant = Some(Grant {
                    endpoint,
                    token,
                    connection_id: update.connection_id,
                    guild_id: update.guild_id,
                    channel_id: update.channel_id,
                    encrypted: update.e2ee_key.is_some(),
                });
            }
            // A peer-to-peer grant has no LiveKit server to listen on. Bots never agree to
            // peer-to-peer, so this should not happen; say so instead of failing silently.
            _ => {
                self.grant = None;
                self.tracker
                    .refused("PEER_TO_PEER", std::time::Instant::now());
            }
        }
    }

    async fn command(
        &mut self,
        command: BotCommand,
        socket: &mut Socket,
    ) -> Result<(), tokio_tungstenite::tungstenite::Error> {
        match command {
            BotCommand::Follow(follow) => self.tracker.set_follow(follow),
            BotCommand::Regrant => {
                // Leaving and joining again is the documented way to get a fresh grant.
                if let Some((place, connection_id)) = self.tracker.bot_place() {
                    self.grant = None;
                    send(
                        socket,
                        &protocol::leave_voice(&place.guild_id, &connection_id),
                    )
                    .await?;
                }
            }
        }
        self.act(socket).await?;
        self.publish();
        Ok(())
    }

    async fn act(
        &mut self,
        socket: &mut Socket,
    ) -> Result<(), tokio_tungstenite::tungstenite::Error> {
        let Some(action) = self.tracker.next_action(std::time::Instant::now()) else {
            return Ok(());
        };
        let frame = match &action {
            Action::Join {
                place,
                connection_id,
            } => protocol::join_voice(&place.guild_id, &place.channel_id, connection_id.as_deref()),
            Action::Leave {
                guild_id,
                connection_id,
            } => protocol::leave_voice(guild_id, connection_id),
        };
        debug!("Fluxer gateway: {action:?}");
        send(socket, &frame).await
    }
}

async fn next_frame(socket: &mut Socket) -> Option<Frame> {
    while let Some(message) = socket.next().await {
        match message {
            Ok(Message::Text(text)) => return serde_json::from_str(&text).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
    None
}

async fn send(
    socket: &mut Socket,
    value: &Value,
) -> Result<(), tokio_tungstenite::tungstenite::Error> {
    socket.send(Message::Text(value.to_string().into())).await
}

async fn close_socket(socket: &mut Socket, code: u16) {
    let frame = CloseFrame {
        code: CloseCode::from(code),
        reason: "".into(),
    };
    let _ = socket.close(Some(frame)).await;
}
