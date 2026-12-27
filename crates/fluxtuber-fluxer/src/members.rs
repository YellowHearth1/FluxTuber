//! The member list of a community the bot is in, so the streamer can pick a friend who is not
//! in voice right now (requirement R23).
//!
//! Facts from Fluxer's source (`GuildMemberController.ts`, `GuildRequestSchemas.ts` and
//! `GuildMemberSchemas.ts`, read 2026-12-27): `GET /v1/guilds/{guild_id}/members` with the bot
//! token (`Authorization: Bot …`) lists members, `limit` 1 to 1000 (1 when left out) and
//! `after` a user id, in user id order. Each member holds `user` (`id`, `username`,
//! `global_name`, `avatar`, `bot`), `nick` and `avatar`. Being a member of the community is all
//! it asks; no special permission.

use std::time::Duration;

use fluxtuber_link::LinkError;
use serde::Serialize;

use crate::protocol::Member;

const TIMEOUT: Duration = Duration::from_secs(15);

/// Members asked for at once: the most Fluxer gives.
const PAGE: usize = 1000;

/// The most members read from one community; a bigger one is cut here and says so.
pub const MOST: usize = 5000;

/// One person of the community, as the settings window shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Someone {
    /// Fluxer user ID.
    pub fluxer_user_id: String,
    /// Best name to show, when the member record has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What a community's list came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    /// People in user id order, without bots.
    pub people: Vec<Someone>,
    /// The community has more than [`MOST`] members; the rest were not read.
    pub cut: bool,
}

/// A snowflake as Fluxer writes it.
fn snowflake(value: &str) -> bool {
    !value.is_empty() && value.len() <= 20 && value.bytes().all(|b| b.is_ascii_digit())
}

/// Reads the member list of `guild_id` on the API at `api` (from discovery, no trailing slash).
pub async fn list(api: &str, token: &str, guild_id: &str) -> Result<Listed, LinkError> {
    if !snowflake(guild_id) {
        return Err(LinkError::BadAddress("community id".into()));
    }
    let http = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("FluxTuber/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| LinkError::Network(e.to_string()))?;
    let api = api.trim_end_matches('/');
    let mut people = Vec::new();
    let mut after: Option<String> = None;
    let mut read = 0;
    loop {
        let mut url = format!("{api}/v1/guilds/{guild_id}/members?limit={PAGE}");
        if let Some(last) = &after {
            url.push_str("&after=");
            url.push_str(last);
        }
        let reply = http
            .get(url)
            .header("Authorization", format!("Bot {token}"))
            .send()
            .await?;
        let status = reply.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(LinkError::Unauthorized);
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(LinkError::Refused("rate_limited".into()));
        }
        if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::NOT_FOUND {
            return Err(LinkError::Refused("not_a_member".into()));
        }
        if !status.is_success() {
            return Err(LinkError::Refused(format!("HTTP {}", status.as_u16())));
        }
        let page: Vec<Member> = reply
            .json()
            .await
            .map_err(|e| LinkError::Protocol(e.to_string()))?;
        let count = page.len();
        read += count;
        let mut last = None;
        for member in page {
            let Some(user) = member.user.as_ref().filter(|u| snowflake(&u.id)) else {
                continue;
            };
            last = Some(user.id.clone());
            if user.bot {
                continue;
            }
            people.push(Someone {
                fluxer_user_id: user.id.clone(),
                name: member.display_name(),
            });
        }
        // A page that ends early, or one that does not move on, is the last one.
        if count < PAGE || last.is_none() || last == after {
            return Ok(Listed { people, cut: false });
        }
        if read >= MOST {
            return Ok(Listed { people, cut: true });
        }
        after = last;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::extract::{Path, Query, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::get;
    use serde_json::{Value, json};

    use super::*;

    /// A pretend instance with `total` members, user ids 1 to `total`; every fifth is a bot.
    async fn instance(total: u64, seen: Arc<Mutex<Vec<String>>>) -> String {
        async fn members(
            State((total, seen)): State<(u64, Arc<Mutex<Vec<String>>>)>,
            Path(guild): Path<String>,
            Query(q): Query<std::collections::HashMap<String, String>>,
            headers: HeaderMap,
        ) -> Response {
            if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("Bot t0ken") {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            if guild != "77" {
                return StatusCode::FORBIDDEN.into_response();
            }
            seen.lock()
                .expect("seen")
                .push(format!("{q:?}", q = (q.get("limit"), q.get("after"))));
            let limit: u64 = q["limit"].parse().expect("limit");
            let after: u64 = q.get("after").map_or(0, |a| a.parse().expect("after"));
            let page: Vec<Value> = (after + 1..=total)
                .take(limit as usize)
                .map(|id| {
                    json!({
                        "user": {"id": id.to_string(), "username": format!("user{id}"),
                                 "global_name": null, "avatar": null, "bot": id % 5 == 0},
                        "nick": if id == 2 { json!("Друг") } else { json!(null) },
                        "roles": [], "joined_at": "2026-12-01T00:00:00Z",
                        "mute": false, "deaf": false
                    })
                })
                .collect();
            axum::Json(page).into_response()
        }
        let app = Router::new()
            .route("/v1/guilds/{guild}/members", get(members))
            .with_state((total, seen));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        format!("http://{address}")
    }

    #[tokio::test]
    async fn reads_every_page_and_leaves_bots_out() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let api = instance(2500, seen.clone()).await;
        let listed = list(&api, "t0ken", "77").await.expect("list");
        assert!(!listed.cut);
        assert_eq!(listed.people.len(), 2000);
        assert_eq!(listed.people[0].name.as_deref(), Some("user1"));
        assert_eq!(listed.people[1].name.as_deref(), Some("Друг"));
        assert!(listed.people.iter().all(|p| p.fluxer_user_id != "5"));
        assert_eq!(
            *seen.lock().expect("seen"),
            [
                "(Some(\"1000\"), None)",
                "(Some(\"1000\"), Some(\"1000\"))",
                "(Some(\"1000\"), Some(\"2000\"))",
            ]
        );
    }

    #[tokio::test]
    async fn a_huge_community_is_cut() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let api = instance(9000, seen.clone()).await;
        let listed = list(&api, "t0ken", "77").await.expect("list");
        assert!(listed.cut);
        assert_eq!(seen.lock().expect("seen").len(), MOST / PAGE);
    }

    #[tokio::test]
    async fn refusals_are_told_apart() {
        let api = instance(3, Arc::default()).await;
        assert!(matches!(
            list(&api, "wrong", "77").await,
            Err(LinkError::Unauthorized)
        ));
        assert!(matches!(
            list(&api, "t0ken", "78").await,
            Err(LinkError::Refused(code)) if code == "not_a_member"
        ));
        assert!(matches!(
            list(&api, "t0ken", "../x").await,
            Err(LinkError::BadAddress(_))
        ));
    }
}
