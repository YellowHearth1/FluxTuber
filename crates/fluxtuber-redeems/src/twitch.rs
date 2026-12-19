//! Twitch channel points: sign-in on a phone with the device code flow, and redemptions over
//! EventSub WebSocket.
//!
//! Facts from dev.twitch.tv (fetched 2026-12-17), written down in docs/RESEARCH.md §5:
//! public clients sign in with the Device Code Grant Flow and need no client secret; their
//! refresh tokens last 30 days and each refresh gives a new one. The EventSub socket sends
//! `session_welcome` first; a subscription must be made within 10 seconds with the session id.
//! When neither an event nor a keepalive arrives within the keepalive time the client
//! reconnects; `session_reconnect` names a new address and keeps the subscriptions.

use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use tracing::{info, warn};

use crate::dispatch::Redemption;
use crate::link::{Backoff, LinkError, LinkState, http_client};
use crate::rules::Source;

/// Permission FluxTuber asks for: reading channel point redemptions, nothing more.
pub const SCOPE: &str = "channel:read:redemptions";
/// The EventSub subscription for new redemptions.
pub const REDEMPTION_ADD: &str = "channel.channel_points_custom_reward_redemption.add";
/// Seconds Twitch may stay silent before sending a keepalive (allowed 10 to 600).
pub const KEEPALIVE_SECONDS: u64 = 30;
/// Extra time on top of the keepalive before we decide the socket is dead.
pub const KEEPALIVE_MARGIN: Duration = Duration::from_secs(5);
/// Time to wait for `session_welcome`; Twitch closes unused sockets after 10 seconds.
pub const WELCOME_TIMEOUT: Duration = Duration::from_secs(10);
/// Extra wait Twitch asks for when polled too fast during sign-in.
pub const SLOW_DOWN_STEP: Duration = Duration::from_secs(5);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Where Twitch lives. Tests point these at a local mock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Sign-in server.
    pub id_base: String,
    /// Helix API.
    pub api_base: String,
    /// EventSub socket, without query.
    pub eventsub_url: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            id_base: "https://id.twitch.tv".into(),
            api_base: "https://api.twitch.tv".into(),
            eventsub_url: "wss://eventsub.wss.twitch.tv/ws".into(),
        }
    }
}

/// Tokens of the signed-in streamer. Kept in the private secrets file only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    /// Short-lived access token.
    pub access_token: String,
    /// Token that gets a new access token.
    pub refresh_token: String,
}

/// A started sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStart {
    /// Kept to poll for tokens. Never shown.
    pub device_code: String,
    /// Code the streamer sees on Twitch's page.
    pub user_code: String,
    /// Page the streamer opens, on any device.
    pub verification_uri: String,
    /// How long the code works.
    pub expires_in: Duration,
    /// How often to poll.
    pub interval: Duration,
}

/// The signed-in channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Numeric user id, the broadcaster id of subscriptions.
    pub user_id: String,
    /// Login name.
    pub login: String,
}

/// A Twitch app (a public client, so no secret).
#[derive(Debug, Clone)]
pub struct Twitch {
    client_id: String,
    endpoints: Endpoints,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: String,
}

impl Twitch {
    /// A client for the app with this client id.
    pub fn new(client_id: &str, endpoints: Endpoints) -> Result<Self, LinkError> {
        let client_id = client_id.trim();
        if client_id.is_empty() || !client_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(LinkError::BadAddress(
                "client id must be letters and digits".into(),
            ));
        }
        Ok(Self {
            client_id: client_id.to_owned(),
            endpoints,
            http: http_client()?,
        })
    }

    /// Starts a sign-in: the streamer opens the page and confirms the code.
    pub async fn device_start(&self) -> Result<DeviceStart, LinkError> {
        let body: Value = self
            .http
            .post(format!("{}/oauth2/device", self.endpoints.id_base))
            .form(&[("client_id", self.client_id.as_str()), ("scopes", SCOPE)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let text = |key: &str| {
            body[key]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| LinkError::Protocol(format!("device answer has no {key}")))
        };
        Ok(DeviceStart {
            device_code: text("device_code")?,
            user_code: text("user_code")?,
            verification_uri: text("verification_uri")?,
            expires_in: Duration::from_secs(body["expires_in"].as_u64().unwrap_or(1800)),
            interval: Duration::from_secs(body["interval"].as_u64().unwrap_or(5).max(1)),
        })
    }

    /// Polls until the streamer confirms, says no or the code runs out.
    pub async fn wait_for_sign_in(&self, start: &DeviceStart) -> Result<Tokens, LinkError> {
        let deadline = tokio::time::Instant::now() + start.expires_in;
        let mut interval = start.interval;
        loop {
            tokio::time::sleep(interval).await;
            if tokio::time::Instant::now() >= deadline {
                return Err(LinkError::Refused("expired".into()));
            }
            let response = self
                .http
                .post(format!("{}/oauth2/token", self.endpoints.id_base))
                .form(&[
                    ("client_id", self.client_id.as_str()),
                    // The reference table says `scopes`, the example says `scope`; send both.
                    ("scopes", SCOPE),
                    ("scope", SCOPE),
                    ("device_code", start.device_code.as_str()),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ])
                .send()
                .await?;
            if response.status().is_success() {
                let t: TokenAnswer = response.json().await?;
                return Ok(Tokens {
                    access_token: t.access_token,
                    refresh_token: t.refresh_token,
                });
            }
            let body: Value = response.json().await.unwrap_or(Value::Null);
            match body["message"].as_str().unwrap_or_default() {
                "authorization_pending" => {}
                "slow_down" => interval += SLOW_DOWN_STEP,
                other => return Err(LinkError::Refused(other.to_owned())),
            }
        }
    }

    /// A new access token. Twitch hands out a new refresh token too; the old one stops working.
    pub async fn refresh(&self, tokens: &Tokens) -> Result<Tokens, LinkError> {
        let response = self
            .http
            .post(format!("{}/oauth2/token", self.endpoints.id_base))
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", tokens.refresh_token.as_str()),
                ("client_id", self.client_id.as_str()),
            ])
            .send()
            .await?;
        if response.status().is_client_error() {
            // "Invalid refresh token": the 30 days ran out or access was taken back.
            return Err(LinkError::Unauthorized);
        }
        let t: TokenAnswer = response.error_for_status()?.json().await?;
        Ok(Tokens {
            access_token: t.access_token,
            refresh_token: t.refresh_token,
        })
    }

    /// Who the access token belongs to.
    pub async fn validate(&self, access_token: &str) -> Result<Identity, LinkError> {
        let body: Value = self
            .http
            .get(format!("{}/oauth2/validate", self.endpoints.id_base))
            .header("Authorization", format!("OAuth {access_token}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        match (body["user_id"].as_str(), body["login"].as_str()) {
            (Some(user_id), Some(login)) => Ok(Identity {
                user_id: user_id.to_owned(),
                login: login.to_owned(),
            }),
            _ => Err(LinkError::Protocol("validate answer has no user".into())),
        }
    }

    async fn subscribe(
        &self,
        access_token: &str,
        user_id: &str,
        session_id: &str,
    ) -> Result<(), LinkError> {
        let response = self
            .http
            .post(format!(
                "{}/helix/eventsub/subscriptions",
                self.endpoints.api_base
            ))
            .bearer_auth(access_token)
            .header("Client-Id", &self.client_id)
            .json(&json!({
                "type": REDEMPTION_ADD,
                "version": "1",
                "condition": { "broadcaster_user_id": user_id },
                "transport": { "method": "websocket", "session_id": session_id },
            }))
            .send()
            .await?;
        if response.status() == reqwest::StatusCode::CONFLICT {
            return Ok(());
        }
        response.error_for_status()?;
        Ok(())
    }

    /// Checks the token, refreshing it once if Twitch refuses it.
    async fn ensure_identity(
        &self,
        tokens: &mut Tokens,
        save: &(impl Fn(&Tokens) + Sync),
    ) -> Result<Identity, LinkError> {
        match self.validate(&tokens.access_token).await {
            Err(LinkError::Unauthorized) => {
                *tokens = self.refresh(tokens).await?;
                save(tokens);
                self.validate(&tokens.access_token).await
            }
            other => other,
        }
    }

    /// Receives redemptions until the sign-in stops working, reconnecting on its own.
    ///
    /// `save` is called with new tokens after every refresh, so they survive a restart.
    pub async fn run(
        &self,
        mut tokens: Tokens,
        save: impl Fn(&Tokens) + Sync,
        out: mpsc::Sender<Redemption>,
        state: watch::Sender<LinkState>,
    ) -> LinkError {
        let mut backoff = Backoff::default();
        loop {
            state.send_replace(LinkState::Connecting);
            let result = match self.ensure_identity(&mut tokens, &save).await {
                Ok(me) => {
                    self.session(&mut tokens, &save, &me, &out, &state, &mut backoff)
                        .await
                }
                Err(e) => Err(e),
            };
            match result {
                Err(LinkError::Unauthorized) => {
                    state.send_replace(LinkState::NeedsSetup {
                        reason: "sign_in_again".into(),
                    });
                    return LinkError::Unauthorized;
                }
                Err(LinkError::Refused(reason)) => {
                    state.send_replace(LinkState::NeedsSetup {
                        reason: reason.clone(),
                    });
                    return LinkError::Refused(reason);
                }
                Err(e) => warn!("Twitch: {e}"),
                Ok(()) => {}
            }
            if out.is_closed() {
                return LinkError::Network("stopped".into());
            }
            tokio::time::sleep(backoff.next_wait()).await;
        }
    }

    async fn session(
        &self,
        tokens: &mut Tokens,
        save: &(impl Fn(&Tokens) + Sync),
        me: &Identity,
        out: &mpsc::Sender<Redemption>,
        state: &watch::Sender<LinkState>,
        backoff: &mut Backoff,
    ) -> Result<(), LinkError> {
        let url = format!(
            "{}?keepalive_timeout_seconds={KEEPALIVE_SECONDS}",
            self.endpoints.eventsub_url
        );
        let (mut socket, mut keepalive) = connect(&url).await?;
        let session_id = keepalive.session_id.clone();
        match self
            .subscribe(&tokens.access_token, &me.user_id, &session_id)
            .await
        {
            Err(LinkError::Unauthorized) => {
                *tokens = self.refresh(tokens).await?;
                save(tokens);
                self.subscribe(&tokens.access_token, &me.user_id, &session_id)
                    .await?;
            }
            other => other?,
        }
        info!("Twitch: receiving redemptions for {}", me.login);
        state.send_replace(LinkState::Connected {
            name: Some(me.login.clone()),
        });
        backoff.reset();
        loop {
            let wait = Duration::from_secs(keepalive.keepalive_seconds) + KEEPALIVE_MARGIN;
            let frame = match tokio::time::timeout(wait, socket.next()).await {
                Err(_) => return Err(LinkError::Network("no keepalive from Twitch".into())),
                Ok(None) => return Ok(()),
                Ok(Some(frame)) => frame.map_err(|e| LinkError::Network(e.to_string()))?,
            };
            let text = match frame {
                Message::Text(text) => text,
                Message::Close(_) => return Ok(()),
                _ => continue,
            };
            match parse_message(&text) {
                Incoming::Redemption(r) => {
                    if out.send(r).await.is_err() {
                        return Ok(());
                    }
                }
                Incoming::Reconnect(new_url) => {
                    // Subscriptions move with the session; the old socket closes after the
                    // new one is welcomed.
                    let (new_socket, welcome) = connect(&new_url).await?;
                    socket = new_socket;
                    keepalive = welcome;
                }
                Incoming::Revoked(status) => {
                    return Err(LinkError::Refused(format!("revoked_{status}")));
                }
                Incoming::Other => {}
            }
        }
    }
}

/// What `session_welcome` told us.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Welcome {
    session_id: String,
    keepalive_seconds: u64,
}

async fn connect(url: &str) -> Result<(Socket, Welcome), LinkError> {
    let (mut socket, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| LinkError::Network(e.to_string()))?;
    let deadline = tokio::time::Instant::now() + WELCOME_TIMEOUT;
    loop {
        let frame = tokio::time::timeout_at(deadline, socket.next())
            .await
            .map_err(|_| LinkError::Network("no welcome from Twitch".into()))?
            .ok_or_else(|| LinkError::Network("socket closed before welcome".into()))?
            .map_err(|e| LinkError::Network(e.to_string()))?;
        if let Message::Text(text) = frame
            && let Some(welcome) = parse_welcome(&text)
        {
            return Ok((socket, welcome));
        }
    }
}

fn parse_welcome(text: &str) -> Option<Welcome> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v["metadata"]["message_type"] != "session_welcome" {
        return None;
    }
    let session = &v["payload"]["session"];
    Some(Welcome {
        session_id: session["id"].as_str()?.to_owned(),
        keepalive_seconds: session["keepalive_timeout_seconds"]
            .as_u64()
            .unwrap_or(KEEPALIVE_SECONDS),
    })
}

/// A socket message, reduced to what matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Incoming {
    Redemption(Redemption),
    Reconnect(String),
    Revoked(String),
    Other,
}

fn parse_message(text: &str) -> Incoming {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Incoming::Other;
    };
    let meta = &v["metadata"];
    match meta["message_type"].as_str() {
        Some("notification") if meta["subscription_type"] == REDEMPTION_ADD => {
            let e = &v["payload"]["event"];
            let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
            match e["id"].as_str() {
                Some(id) => Incoming::Redemption(Redemption {
                    source: Source::Twitch,
                    id: id.to_owned(),
                    reward_id: text(&e["reward"]["id"]),
                    reward_title: text(&e["reward"]["title"]),
                    viewer: text(&e["user_name"]),
                    input: text(&e["user_input"]),
                }),
                None => Incoming::Other,
            }
        }
        Some("session_reconnect") => match v["payload"]["session"]["reconnect_url"].as_str() {
            Some(url) if url.starts_with("wss://") || url.starts_with("ws://") => {
                Incoming::Reconnect(url.to_owned())
            }
            _ => Incoming::Other,
        },
        Some("revocation") => Incoming::Revoked(
            v["payload"]["subscription"]["status"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned(),
        ),
        _ => Incoming::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_read_as_documented() {
        let welcome = r#"{"metadata":{"message_id":"m","message_type":"session_welcome","message_timestamp":"t"},"payload":{"session":{"id":"S1","status":"connected","keepalive_timeout_seconds":12,"reconnect_url":null,"connected_at":"t"}}}"#;
        assert_eq!(
            parse_welcome(welcome),
            Some(Welcome {
                session_id: "S1".into(),
                keepalive_seconds: 12
            })
        );
        let note = r#"{"metadata":{"message_id":"m2","message_type":"notification","message_timestamp":"t","subscription_type":"channel.channel_points_custom_reward_redemption.add","subscription_version":"1"},"payload":{"subscription":{},"event":{"id":"E1","broadcaster_user_id":"1","user_id":"9","user_login":"ann","user_name":"Ann","user_input":"Olya","status":"unfulfilled","reward":{"id":"R1","title":"Bonk","cost":100,"prompt":""},"redeemed_at":"t"}}}"#;
        let Incoming::Redemption(r) = parse_message(note) else {
            panic!("not a redemption")
        };
        assert_eq!(
            (r.id.as_str(), r.reward_title.as_str(), r.input.as_str()),
            ("E1", "Bonk", "Olya")
        );
        let reconnect = r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"wss://x/ws?id=1"}}}"#;
        assert_eq!(
            parse_message(reconnect),
            Incoming::Reconnect("wss://x/ws?id=1".into())
        );
        let bad = r#"{"metadata":{"message_type":"session_reconnect"},"payload":{"session":{"reconnect_url":"file:///etc"}}}"#;
        assert_eq!(parse_message(bad), Incoming::Other);
        let revoked = r#"{"metadata":{"message_type":"revocation"},"payload":{"subscription":{"status":"authorization_revoked"}}}"#;
        assert_eq!(
            parse_message(revoked),
            Incoming::Revoked("authorization_revoked".into())
        );
    }

    #[test]
    fn client_ids_are_checked() {
        assert!(Twitch::new("abc123", Endpoints::default()).is_ok());
        for bad in ["", "a b", "x/../y"] {
            assert!(Twitch::new(bad, Endpoints::default()).is_err(), "{bad}");
        }
    }
}
