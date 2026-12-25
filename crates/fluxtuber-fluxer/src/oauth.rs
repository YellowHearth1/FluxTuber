//! Sign-in with Fluxer for people joining the host's room (docs/instance-voice/DESIGN.md §5.2):
//! the authorization code grant with PKCE `S256`, scope `identify` only.
//!
//! Facts from Fluxer's documentation (`http-api/oauth2.mdx`, read 2026-12-25): the browser goes
//! to `GET /v1/oauth2/authorize` on the API, which sends it on to the consent screen; the code
//! comes back to the redirect address and lasts 10 minutes, once. `POST /v1/oauth2/token` takes
//! a form body with the client id and secret (there are no public clients), the code, the
//! redirect address and the PKCE verifier. `GET /v1/oauth2/userinfo` with the access token gives
//! `id`, `username`, `global_name`, `avatar`, `bot` and `system`. `POST /v1/oauth2/token/revoke`
//! deletes the tokens. FluxTuber uses the access token once, for the user information, and
//! revokes it at once: it never keeps a guest's Fluxer token.

use std::time::Duration;

use fluxtuber_link::LinkError;
use serde::Deserialize;

const TIMEOUT: Duration = Duration::from_secs(15);

/// The host's Fluxer application, as an OAuth client: the bot's application id and its client
/// secret, on the instance's API.
#[derive(Debug, Clone)]
pub struct Client {
    api: String,
    client_id: String,
    secret: String,
    http: reqwest::Client,
}

/// Who signed in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UserInfo {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub bot: bool,
    #[serde(default)]
    pub system: bool,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: String,
}

/// Percent-encodes a query or form value.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl Client {
    /// `api` is the instance's API base address from discovery, without a trailing slash.
    pub fn new(api: &str, client_id: &str, secret: &str) -> Result<Self, LinkError> {
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("FluxTuber/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| LinkError::Network(e.to_string()))?;
        Ok(Self {
            api: api.trim_end_matches('/').to_owned(),
            client_id: client_id.to_owned(),
            secret: secret.to_owned(),
            http,
        })
    }

    /// Where the guest's browser goes to sign in.
    pub fn authorize_url(&self, redirect_uri: &str, state: &str, challenge: &str) -> String {
        format!(
            "{}/v1/oauth2/authorize?response_type=code&client_id={}&redirect_uri={}&scope=identify&state={}&code_challenge={}&code_challenge_method=S256",
            self.api,
            encode(&self.client_id),
            encode(redirect_uri),
            encode(state),
            encode(challenge),
        )
    }

    /// Turns the code from the callback into who signed in, then revokes the token it got.
    pub async fn sign_in(
        &self,
        code: &str,
        redirect_uri: &str,
        verifier: &str,
    ) -> Result<UserInfo, LinkError> {
        let reply = self
            .http
            .post(format!("{}/v1/oauth2/token", self.api))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("code_verifier", verifier),
                ("client_id", &self.client_id),
                ("client_secret", &self.secret),
            ])
            .send()
            .await?;
        if !reply.status().is_success() {
            let status = reply.status();
            let why = reply
                .json::<ErrorReply>()
                .await
                .map_or_else(|_| format!("HTTP {status}"), |e| e.error);
            return Err(LinkError::Refused(why));
        }
        let token = reply
            .json::<TokenReply>()
            .await
            .map_err(|e| LinkError::Protocol(e.to_string()))?
            .access_token;
        let user = self
            .http
            .get(format!("{}/v1/oauth2/userinfo", self.api))
            .bearer_auth(&token)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status);
        // Whatever the user information said, the token is not kept.
        let revoked = self
            .http
            .post(format!("{}/v1/oauth2/token/revoke", self.api))
            .form(&[
                ("token", token.as_str()),
                ("token_type_hint", "access_token"),
                ("client_id", &self.client_id),
                ("client_secret", &self.secret),
            ])
            .send()
            .await;
        if let Err(e) = revoked {
            tracing::warn!("could not revoke a sign-in token: {e}");
        }
        user?
            .json::<UserInfo>()
            .await
            .map_err(|e| LinkError::Protocol(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_address_carries_every_part_encoded() {
        let c = Client::new("https://api.example/", "123", "s").expect("client");
        let url = c.authorize_url("https://tuber.example/auth/fluxer/callback", "st", "ch_-");
        assert_eq!(
            url,
            "https://api.example/v1/oauth2/authorize?response_type=code&client_id=123\
             &redirect_uri=https%3A%2F%2Ftuber.example%2Fauth%2Ffluxer%2Fcallback&scope=identify\
             &state=st&code_challenge=ch_-&code_challenge_method=S256"
        );
    }
}
