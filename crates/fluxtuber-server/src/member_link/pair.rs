//! The program's side of pairing: ask the friend's door, show the code, wait for the answer.

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use super::{Link, LinkState, Saved, socket, stop};
use crate::http::AppState;

/// How often the door is asked whether the streamer said yes.
const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Deserialize)]
pub struct Started {
    pub pair_id: String,
    pub pair_secret: String,
    pub code: String,
    pub sign_in_url: String,
    pub expires_in: u64,
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(fluxtuber_link::HTTP_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(fluxtuber_link::CLIENT_NAME)
        .build()
        .map_err(|_| "unreachable".to_owned())
}

/// Asks the door to pair; an error is a short code for the window.
pub async fn start(link: &Link, device_name: &str) -> Result<Started, String> {
    let reply = client()?
        .post(format!("{}/guest/pair", link.base))
        .json(&json!({"device_name": device_name, "invite": link.invite}))
        .send()
        .await
        .map_err(|_| "unreachable".to_owned())?;
    if !reply.status().is_success() {
        let code = reply
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v["error"].as_str().map(str::to_owned));
        return Err(code.unwrap_or_else(|| "not_a_room".to_owned()));
    }
    let mut started: Started = reply.json().await.map_err(|_| "not_a_room".to_owned())?;
    // The page the streamer opens is on the door the program talks to, whatever the answer
    // named: only its path and query are taken.
    let url = reqwest::Url::parse(&started.sign_in_url).map_err(|_| "not_a_room".to_owned())?;
    if !(url.path().starts_with("/join/") || url.path() == "/guest") {
        return Err("not_a_room".to_owned());
    }
    started.sign_in_url = format!(
        "{}{}{}",
        link.base,
        url.path(),
        url.query().map(|q| format!("?{q}")).unwrap_or_default()
    );
    Ok(started)
}

#[derive(Deserialize)]
struct Answer {
    state: String,
    #[serde(default)]
    device_token: String,
    #[serde(default)]
    person: String,
}

/// Asks every [`POLL`] until the streamer answers or the pairing runs out.
pub async fn wait(state: Arc<AppState>, link: Link, started: Started) {
    let Ok(http) = client() else {
        stop(&state, "unreachable", false);
        return;
    };
    let until = std::time::Instant::now() + Duration::from_secs(started.expires_in.min(900));
    while std::time::Instant::now() < until {
        tokio::time::sleep(POLL).await;
        let reply = http
            .post(format!("{}/guest/pair/collect", link.base))
            .json(&json!({"pair_id": started.pair_id, "pair_secret": started.pair_secret}))
            .send()
            .await;
        // A lost answer is asked again; the door keeps the pairing for ten minutes.
        let Ok(reply) = reply else { continue };
        let Ok(answer) = reply.json::<Answer>().await else {
            continue;
        };
        match answer.state.as_str() {
            "waiting" => {}
            "approved" if !answer.device_token.is_empty() => {
                let saved = Saved {
                    base: link.base.clone(),
                    token: answer.device_token,
                    person: answer.person,
                };
                if let Err(e) = state.member_link.save(Some(saved.clone())) {
                    tracing::warn!("could not keep the room's device token: {e}");
                    stop(&state, "server", false);
                    return;
                }
                *super::lock(&state.member_link.pairing) = None;
                state.member_link.set_state(LinkState::Connecting);
                socket::run(state, saved).await;
                return;
            }
            "denied" => {
                stop(&state, "denied", false);
                return;
            }
            _ => {
                stop(&state, "expired", false);
                return;
            }
        }
    }
    stop(&state, "expired", false);
}
