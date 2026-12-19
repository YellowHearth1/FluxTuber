//! What every network client in FluxTuber shares: connection state, errors and reconnect
//! timing. Used by the redeem clients (Twitch, SyrnykCast) and the Fluxer bot.

use std::time::Duration;

use serde::Serialize;
use thiserror::Error;

/// First wait before reconnecting; doubled after every failure up to [`MAX_BACKOFF`].
pub const FIRST_BACKOFF: Duration = Duration::from_secs(1);
/// Longest wait between reconnects.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// Time limit for one HTTP request.
pub const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
/// Name FluxTuber gives itself on other services.
pub const CLIENT_NAME: &str = "FluxTuber";

/// How a platform connection is doing, shown on the control page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkState {
    /// Not set up.
    Off,
    /// Waiting for the streamer to approve FluxTuber on the platform.
    Pairing {
        /// Code to check on the platform's page.
        code: String,
        /// Page where the streamer approves.
        approve_url: String,
    },
    /// Connecting or reconnecting.
    Connecting,
    /// Receiving redemptions.
    Connected {
        /// Channel or site name, when the platform tells it.
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Stopped; the streamer has to act (sign in again, approve again).
    NeedsSetup {
        /// Short reason code for the control page.
        reason: String,
    },
}

/// Something went wrong talking to a platform.
#[derive(Debug, Error)]
pub enum LinkError {
    /// The address is not usable.
    #[error("bad address: {0}")]
    BadAddress(String),
    /// Network, TLS or timeout.
    #[error("network: {0}")]
    Network(String),
    /// The platform refused our token.
    #[error("not authorized")]
    Unauthorized,
    /// The platform answered something we do not understand.
    #[error("unexpected answer: {0}")]
    Protocol(String),
    /// The platform refused with a reason code.
    #[error("refused: {0}")]
    Refused(String),
}

impl From<reqwest::Error> for LinkError {
    fn from(e: reqwest::Error) -> Self {
        if e.status() == Some(reqwest::StatusCode::UNAUTHORIZED) {
            LinkError::Unauthorized
        } else if e.is_decode() {
            LinkError::Protocol(e.to_string())
        } else {
            LinkError::Network(e.to_string())
        }
    }
}

/// An HTTP client with our timeout and name.
pub fn http_client() -> Result<reqwest::Client, LinkError> {
    reqwest::Client::builder()
        .timeout(HTTP_TIMEOUT)
        .user_agent(concat!("FluxTuber/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| LinkError::Network(e.to_string()))
}

/// Waits that grow after each failure and reset after a success.
#[derive(Debug)]
pub struct Backoff {
    next: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self {
            next: FIRST_BACKOFF,
        }
    }
}

impl Backoff {
    /// The wait to use now; the following one is twice as long.
    pub fn next_wait(&mut self) -> Duration {
        let wait = self.next;
        self.next = (self.next * 2).min(MAX_BACKOFF);
        wait
    }

    /// Back to the shortest wait after a connection worked.
    pub fn reset(&mut self) {
        self.next = FIRST_BACKOFF;
    }
}

/// Turns `http(s)://host/...` into the matching `ws(s)://host/...`.
pub fn websocket_url(http_url: &str) -> Result<String, LinkError> {
    if let Some(rest) = http_url.strip_prefix("https://") {
        Ok(format!("wss://{rest}"))
    } else if let Some(rest) = http_url.strip_prefix("http://") {
        Ok(format!("ws://{rest}"))
    } else {
        Err(LinkError::BadAddress(http_url.into()))
    }
}

/// Checks a site address typed by the streamer and drops a trailing slash.
pub fn normalize_base_url(url: &str) -> Result<String, LinkError> {
    let url = url.trim().trim_end_matches('/');
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| LinkError::BadAddress("must start with http:// or https://".into()))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty()
        || host.contains('@')
        || rest.contains(['?', '#'])
        || url.contains(char::is_whitespace)
    {
        return Err(LinkError::BadAddress(url.into()));
    }
    Ok(url.to_owned())
}
