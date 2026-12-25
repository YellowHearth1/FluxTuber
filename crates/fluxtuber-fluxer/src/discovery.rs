//! Finding a Fluxer instance's Gateway address.
//!
//! Facts from Fluxer's documentation (`http-api/instance.mdx`) and the official client
//! (`fluxer-instance-bootstrap/src/Discovery.ts`, read 2026-12-17): `GET /.well-known/fluxer`
//! on the instance returns `endpoints.gateway`, a `ws://` or `wss://` URL. The official client
//! tries the origin, then the address's own path, then `/api`, and never follows a redirect.

use std::time::Duration;

use fluxtuber_link::{LinkError, normalize_base_url};
use serde::Deserialize;

use crate::protocol::API_VERSION;

/// Instance used when the streamer did not choose another one.
pub const DEFAULT_INSTANCE: &str = "https://fluxer.app";
const DISCOVERY_PATH: &str = "/.well-known/fluxer";
const CONVENTIONAL_PATH: &str = "/api";
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Deserialize)]
struct Discovery {
    endpoints: Endpoints,
}

#[derive(Debug, Deserialize)]
struct Endpoints {
    gateway: String,
    #[serde(default)]
    webapp: Option<String>,
    #[serde(default)]
    media: Option<String>,
    #[serde(default)]
    api: Option<String>,
    #[serde(default)]
    api_public: Option<String>,
}

/// What the instance said about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Gateway address, checked.
    pub gateway: String,
    /// Web app base address, when the instance names a usable one.
    pub webapp: Option<String>,
    /// Where profile pictures are served (Fluxer's `endpoints.media`), when usable.
    pub media: Option<String>,
    /// The HTTP API for bots and other programs (`endpoints.api_public`, else `endpoints.api`),
    /// where sign-in with Fluxer starts and finishes.
    pub api: Option<String>,
}

/// A web address from discovery, or `None` when it is not a plain http(s) base address.
fn web_address(value: Option<&str>) -> Option<String> {
    value
        .and_then(|w| normalize_base_url(w).ok())
        .filter(|w| w.starts_with("https://") || w.starts_with("http://"))
}

/// Turns what the streamer typed (`fluxer.app`, `https://chat.example.org/`) into a base URL.
pub fn normalize_instance(input: &str) -> Result<String, LinkError> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(DEFAULT_INSTANCE.to_owned());
    }
    if input.contains("://") {
        normalize_base_url(input)
    } else {
        normalize_base_url(&format!("https://{input}"))
    }
}

/// Addresses to try, in the official client's order.
pub fn candidates(instance: &str) -> Result<Vec<String>, LinkError> {
    let base = normalize_instance(instance)?;
    let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
    let (origin, path) = match base[scheme_end..].find('/') {
        Some(i) => base.split_at(scheme_end + i),
        None => (base.as_str(), ""),
    };
    let mut list = vec![format!("{origin}{DISCOVERY_PATH}")];
    if !path.is_empty() && path != CONVENTIONAL_PATH {
        list.push(format!("{origin}{path}{DISCOVERY_PATH}"));
    }
    list.push(format!("{origin}{CONVENTIONAL_PATH}{DISCOVERY_PATH}"));
    Ok(list)
}

/// Checks a Gateway address typed by hand or found by discovery.
pub fn check_gateway_url(url: &str) -> Result<String, LinkError> {
    let url = url.trim().trim_end_matches('/');
    let rest = url
        .strip_prefix("wss://")
        .or_else(|| url.strip_prefix("ws://"))
        .ok_or_else(|| LinkError::BadAddress("gateway must start with ws:// or wss://".into()))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains('@') || url.contains(char::is_whitespace) {
        return Err(LinkError::BadAddress(url.into()));
    }
    Ok(url.to_owned())
}

/// The address to open: the Gateway URL with the version and encoding the bot speaks.
pub fn connect_url(gateway: &str) -> String {
    let joiner = if gateway.contains('?') { '&' } else { '?' };
    format!("{gateway}{joiner}v={API_VERSION}&encoding=json")
}

/// Asks the instance for its Gateway and web app addresses.
pub async fn find_gateway(instance: &str) -> Result<Found, LinkError> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("FluxTuber/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| LinkError::Network(e.to_string()))?;
    let mut last = LinkError::Protocol("no discovery address".into());
    for url in candidates(instance)? {
        match client.get(&url).send().await {
            Ok(reply) if reply.status().is_success() => match reply.json::<Discovery>().await {
                Ok(found) => {
                    return Ok(Found {
                        gateway: check_gateway_url(&found.endpoints.gateway)?,
                        webapp: web_address(found.endpoints.webapp.as_deref()),
                        media: web_address(found.endpoints.media.as_deref()),
                        api: web_address(
                            found
                                .endpoints
                                .api_public
                                .as_deref()
                                .or(found.endpoints.api.as_deref()),
                        ),
                    });
                }
                Err(e) => last = LinkError::Protocol(format!("{url}: {e}")),
            },
            Ok(reply) => last = LinkError::Protocol(format!("{url}: HTTP {}", reply.status())),
            Err(e) => last = LinkError::from(e),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_follow_the_official_order() {
        assert_eq!(
            candidates("fluxer.app").expect("ok"),
            vec![
                "https://fluxer.app/.well-known/fluxer",
                "https://fluxer.app/api/.well-known/fluxer"
            ]
        );
        assert_eq!(
            candidates("http://127.0.0.1:9/chat/").expect("ok"),
            vec![
                "http://127.0.0.1:9/.well-known/fluxer",
                "http://127.0.0.1:9/chat/.well-known/fluxer",
                "http://127.0.0.1:9/api/.well-known/fluxer"
            ]
        );
        assert_eq!(normalize_instance("").expect("ok"), DEFAULT_INSTANCE);
        assert!(candidates("ftp://x").is_err());
    }

    #[test]
    fn only_plain_web_addresses_are_kept() {
        assert_eq!(
            web_address(Some("https://media.example/")).as_deref(),
            Some("https://media.example")
        );
        assert_eq!(web_address(Some("javascript:alert(1)")), None);
        assert_eq!(web_address(Some("https://a@b")), None);
        assert_eq!(web_address(None), None);
    }

    #[test]
    fn gateway_address_is_checked() {
        assert_eq!(
            check_gateway_url("wss://gateway.example.com/").expect("ok"),
            "wss://gateway.example.com"
        );
        assert!(check_gateway_url("https://gateway.example.com").is_err());
        assert!(check_gateway_url("wss://user@host").is_err());
        assert_eq!(
            connect_url("wss://g.example"),
            "wss://g.example?v=1&encoding=json"
        );
        assert_eq!(
            connect_url("ws://g/x?a=1"),
            "ws://g/x?a=1&v=1&encoding=json"
        );
    }
}
