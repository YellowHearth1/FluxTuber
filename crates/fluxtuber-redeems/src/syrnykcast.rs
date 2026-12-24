//! SyrnykCast points (<https://github.com/YellowHearth1/syrnykcast>): pairing, the event
//! socket and marking redemptions done.
//!
//! Facts from SyrnykCast's own source (`crates/syrnykcast/src/http/rewards.rs`, read
//! 2026-12-17): a program asks with `POST /api/v1/app/pair`, the owner approves in the creator
//! panel, and the program collects a `sca_…` token with `POST /api/v1/app/pair/collect`. Every
//! other call carries `Authorization: Bearer sca_…`. The event socket at `/api/v1/app/events`
//! sends `hello`, `redemption`, `redemption_status` and `rewards_changed` frames and closes on
//! lag, after which the program reloads the queue.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header};
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::{debug, info, warn};

use crate::dispatch::Redemption;
use crate::link::{
    Backoff, CLIENT_NAME, LinkError, LinkState, http_client, normalize_base_url, websocket_url,
};
use crate::rules::Source;

/// How often FluxTuber asks whether the owner approved the pairing.
pub const COLLECT_INTERVAL: Duration = Duration::from_secs(2);
/// Unfulfilled redemptions younger than this are played after a (re)connect. Older ones stay
/// in the SyrnykCast queue for the streamer to handle by hand.
pub const REPLAY_WINDOW_MS: i64 = 120_000;
/// Redemptions asked for after a reconnect.
pub const REPLAY_LIMIT: u32 = 50;

/// A started pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairStart {
    /// Request id, kept to collect the token.
    pub id: String,
    /// Request secret, kept to collect the token. Never shown.
    pub secret: String,
    /// Short code the owner compares in the panel.
    pub code: String,
    /// How long the request stays open.
    pub expires_in: Duration,
    /// Where the owner approves.
    pub approve_url: String,
}

/// Answer to a collect call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Collected {
    /// Not answered yet.
    Waiting,
    /// Approved; the token is handed out this once.
    Approved(String),
    /// The owner said no.
    Denied,
    /// Expired or already collected.
    Gone,
}

/// One redemption as SyrnykCast sends it.
#[derive(Debug, Clone, Deserialize)]
struct ScRedemption {
    id: String,
    reward_id: String,
    reward_title: String,
    display_name: String,
    #[serde(default)]
    input: String,
    status: String,
    created_at: i64,
}

impl From<ScRedemption> for Redemption {
    fn from(r: ScRedemption) -> Self {
        Redemption {
            source: Source::Syrnykcast,
            id: r.id,
            reward_id: r.reward_id,
            reward_title: r.reward_title,
            viewer: r.display_name,
            input: r.input,
            happened: crate::rules::Happened::Reward,
        }
    }
}

/// A SyrnykCast site.
#[derive(Debug, Clone)]
pub struct SyrnykCast {
    base: String,
    http: reqwest::Client,
}

impl SyrnykCast {
    /// A client for the site at `base_url`, for example `https://cast.example.org`.
    pub fn new(base_url: &str) -> Result<Self, LinkError> {
        Ok(Self {
            base: normalize_base_url(base_url)?,
            http: http_client()?,
        })
    }

    /// The site address without a trailing slash.
    pub fn base_url(&self) -> &str {
        &self.base
    }

    /// Asks the owner to let FluxTuber in. Refused with `pairing_closed` when the owner has
    /// not opened pairing in the panel.
    pub async fn pair(&self) -> Result<PairStart, LinkError> {
        let response = self
            .http
            .post(format!("{}/api/v1/app/pair", self.base))
            .json(&json!({ "name": CLIENT_NAME }))
            .send()
            .await?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let code = body["code"].as_str().unwrap_or("refused");
            return Err(LinkError::Refused(code.to_owned()));
        }
        let text = |key: &str| {
            body[key]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| LinkError::Protocol(format!("pair answer has no {key}")))
        };
        let approve_path = body["approve_path"].as_str().unwrap_or("/admin#rewards");
        Ok(PairStart {
            id: text("id")?,
            secret: text("secret")?,
            code: text("code")?,
            expires_in: Duration::from_millis(body["expires_in_ms"].as_u64().unwrap_or(600_000)),
            approve_url: format!("{}{}", self.base, approve_path),
        })
    }

    /// Asks whether the owner approved.
    pub async fn collect(&self, id: &str, secret: &str) -> Result<Collected, LinkError> {
        let body: Value = self
            .http
            .post(format!("{}/api/v1/app/pair/collect", self.base))
            .json(&json!({ "id": id, "secret": secret }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(match body["status"].as_str() {
            Some("waiting") => Collected::Waiting,
            Some("approved") => match body["token"].as_str() {
                Some(token) => Collected::Approved(token.to_owned()),
                None => return Err(LinkError::Protocol("approved without a token".into())),
            },
            Some("denied") => Collected::Denied,
            Some("gone") => Collected::Gone,
            other => return Err(LinkError::Protocol(format!("collect status {other:?}"))),
        })
    }

    /// Asks every [`COLLECT_INTERVAL`] until the owner answers or the request expires.
    pub async fn wait_for_approval(&self, start: &PairStart) -> Result<String, LinkError> {
        let deadline = tokio::time::Instant::now() + start.expires_in;
        loop {
            match self.collect(&start.id, &start.secret).await? {
                Collected::Approved(token) => return Ok(token),
                Collected::Denied => return Err(LinkError::Refused("denied".into())),
                Collected::Gone => return Err(LinkError::Refused("expired".into())),
                Collected::Waiting => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(LinkError::Refused("expired".into()));
            }
            tokio::time::sleep(COLLECT_INTERVAL).await;
        }
    }

    /// The site's name, which also proves the token works.
    pub async fn site_name(&self, token: &str) -> Result<String, LinkError> {
        let body: Value = self
            .http
            .get(format!("{}/api/v1/app/whoami", self.base))
            .bearer_auth(token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(body["site_name"].as_str().unwrap_or_default().to_owned())
    }

    /// Marks a redemption as done, so it leaves the streamer's queue.
    pub async fn mark_done(&self, token: &str, redemption_id: &str) -> Result<(), LinkError> {
        self.http
            .put(format!(
                "{}/api/v1/app/redemptions/{}",
                self.base,
                path_part(redemption_id)
            ))
            .bearer_auth(token)
            .json(&json!({ "status": "fulfilled" }))
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    async fn recent_unfulfilled(&self, token: &str) -> Result<Vec<ScRedemption>, LinkError> {
        let list: Vec<ScRedemption> = self
            .http
            .get(format!("{}/api/v1/app/redemptions", self.base))
            .bearer_auth(token)
            .query(&[
                ("status", "unfulfilled"),
                ("limit", &REPLAY_LIMIT.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let oldest = unix_ms().saturating_sub(REPLAY_WINDOW_MS);
        let mut fresh: Vec<_> = list
            .into_iter()
            .filter(|r| r.status == "unfulfilled" && r.created_at >= oldest)
            .collect();
        fresh.sort_by_key(|r| r.created_at);
        Ok(fresh)
    }

    /// Receives redemptions until the token stops working, reconnecting on its own.
    ///
    /// Every new unfulfilled redemption goes to `out`. Returns when the token was refused or
    /// `out` was closed; the state then says what the streamer has to do.
    pub async fn run(
        &self,
        token: &str,
        out: mpsc::Sender<Redemption>,
        state: watch::Sender<LinkState>,
    ) -> LinkError {
        let mut backoff = Backoff::default();
        loop {
            state.send_replace(LinkState::Connecting);
            match self.session(token, &out, &state, &mut backoff).await {
                Err(LinkError::Unauthorized) => {
                    state.send_replace(LinkState::NeedsSetup {
                        reason: "token_refused".into(),
                    });
                    return LinkError::Unauthorized;
                }
                Err(e) => warn!("SyrnykCast: {e}"),
                Ok(()) => debug!("SyrnykCast socket closed"),
            }
            if out.is_closed() {
                return LinkError::Network("stopped".into());
            }
            tokio::time::sleep(backoff.next_wait()).await;
        }
    }

    /// One connection: socket, then the missed queue, then live frames.
    async fn session(
        &self,
        token: &str,
        out: &mpsc::Sender<Redemption>,
        state: &watch::Sender<LinkState>,
        backoff: &mut Backoff,
    ) -> Result<(), LinkError> {
        let name = self.site_name(token).await?;
        let mut request = websocket_url(&format!("{}/api/v1/app/events", self.base))?
            .into_client_request()
            .map_err(|e| LinkError::BadAddress(e.to_string()))?;
        let bearer = HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| LinkError::Protocol("token has odd characters".into()))?;
        request.headers_mut().insert(header::AUTHORIZATION, bearer);
        let (mut socket, _) = tokio_tungstenite::connect_async(request)
            .await
            .map_err(socket_error)?;
        info!("SyrnykCast: connected to {}", self.base);
        state.send_replace(LinkState::Connected {
            name: Some(name).filter(|n| !n.is_empty()),
        });
        backoff.reset();
        // Anything redeemed while we were away; the dispatcher drops repeats.
        for r in self.recent_unfulfilled(token).await? {
            if out.send(r.into()).await.is_err() {
                return Ok(());
            }
        }
        while let Some(frame) = socket.next().await {
            let text = match frame.map_err(socket_error)? {
                Message::Text(text) => text,
                Message::Close(_) => return Ok(()),
                // Pings are answered by the library.
                _ => continue,
            };
            if let Some(r) = parse_frame(&text)
                && out.send(r).await.is_err()
            {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// A new unfulfilled redemption from a socket frame, if the frame is one.
fn parse_frame(text: &str) -> Option<Redemption> {
    let value: Value = serde_json::from_str(text).ok()?;
    if value["t"] != "redemption" {
        return None;
    }
    let r: ScRedemption = serde_json::from_value(value["redemption"].clone()).ok()?;
    (r.status == "unfulfilled").then(|| r.into())
}

fn socket_error(e: tungstenite::Error) -> LinkError {
    match e {
        tungstenite::Error::Http(response) if response.status() == StatusCode::UNAUTHORIZED => {
            LinkError::Unauthorized
        }
        other => LinkError::Network(other.to_string()),
    }
}

/// Keeps an id that goes into a URL path to safe characters.
fn path_part(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect()
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_other_than_new_redemptions_are_ignored() {
        let new = r##"{"t":"redemption","redemption":{"id":"r1","reward_id":"w","reward_title":"Bonk","color":"#fff","person_id":"p","display_name":"Ann","input":"Olya","cost":5,"status":"unfulfilled","created_at":1,"updated_at":1}}"##;
        let r = parse_frame(new).expect("redemption");
        assert_eq!(
            (r.id.as_str(), r.viewer.as_str(), r.input.as_str()),
            ("r1", "Ann", "Olya")
        );
        let done = new.replace("\"unfulfilled\"", "\"fulfilled\"");
        assert!(parse_frame(&done).is_none());
        for other in [
            r#"{"t":"hello","token_name":"x","api_version":1}"#,
            r#"{"t":"rewards_changed"}"#,
            "not json",
        ] {
            assert!(parse_frame(other).is_none(), "{other}");
        }
    }

    #[test]
    fn ids_in_paths_are_cleaned() {
        assert_eq!(path_part("abc-1_2"), "abc-1_2");
        assert_eq!(path_part("../x?y"), "xy");
    }
}
