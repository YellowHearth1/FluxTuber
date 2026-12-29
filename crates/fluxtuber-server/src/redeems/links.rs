//! Connecting the platforms whose redemptions play effects: pairing with a SyrnykCast site and
//! signing in to Twitch, then keeping each connection running in the background.

use std::sync::Arc;

use fluxtuber_redeems::link::LinkState;
use fluxtuber_redeems::syrnykcast::SyrnykCast;
use fluxtuber_redeems::twitch::{Tokens, Twitch};
use tracing::{info, warn};

use super::replace_task;
use crate::http::AppState;

/// Starts pairing with a SyrnykCast site. Returns once the request is open; approval is
/// awaited in the background and the connection starts by itself.
pub async fn connect_syrnykcast(state: &Arc<AppState>, url: &str) -> Result<LinkState, String> {
    let client = SyrnykCast::new(url).map_err(|e| e.to_string())?;
    let start = client.pair().await.map_err(|e| match e {
        fluxtuber_redeems::link::LinkError::Refused(code) => code,
        other => other.to_string(),
    })?;
    let pairing = LinkState::Pairing {
        code: start.code.clone(),
        approve_url: start.approve_url.clone(),
    };
    {
        let mut inner = state.redeems.lock();
        if let Some(task) = inner.syrnykcast_task.take() {
            task.abort();
        }
        inner.settings.syrnykcast_url = Some(client.base_url().to_owned());
        state
            .redeems
            .save_settings(&inner)
            .map_err(|e| e.to_string())?;
    }
    state.redeems.syrnykcast_state.send_replace(pairing.clone());
    let task_state = state.clone();
    // The lock is held while spawning so the handle is stored before the task can use it.
    let mut inner = state.redeems.lock();
    let task = tokio::spawn(async move {
        match client.wait_for_approval(&start).await {
            Ok(token) => {
                {
                    let mut inner = task_state.redeems.lock();
                    inner.secrets.syrnykcast_token = Some(token.clone());
                    if let Err(e) = task_state.redeems.save_secrets(&inner) {
                        warn!("cannot save the SyrnykCast token: {e}");
                    }
                }
                info!("SyrnykCast: FluxTuber was approved");
                run_syrnykcast(&task_state, client, token);
            }
            Err(e) => {
                let reason = match e {
                    fluxtuber_redeems::link::LinkError::Refused(r) => r,
                    other => other.to_string(),
                };
                task_state
                    .redeems
                    .syrnykcast_state
                    .send_replace(LinkState::NeedsSetup { reason });
            }
        }
    });
    replace_task(&mut inner.syrnykcast_task, task.abort_handle());
    drop(inner);
    Ok(pairing)
}

pub(super) fn run_syrnykcast(state: &Arc<AppState>, client: SyrnykCast, token: String) {
    let sender = state.redeems.sender.clone();
    let link = state.redeems.syrnykcast_state.clone();
    let mut inner = state.redeems.lock();
    let task = tokio::spawn(async move {
        client.run(&token, sender, link).await;
    });
    replace_task(&mut inner.syrnykcast_task, task.abort_handle());
}

/// Starts Twitch sign-in. Returns the code and page for the streamer; tokens are awaited in
/// the background and the connection starts by itself.
pub async fn connect_twitch(state: &Arc<AppState>, client_id: &str) -> Result<LinkState, String> {
    let client = Twitch::new(client_id, state.redeems.twitch_endpoints.clone())
        .map_err(|e| e.to_string())?;
    let scopes = fluxtuber_redeems::twitch::scopes_for(&state.redeems.lock().settings.rules);
    let start = client
        .device_start(&scopes)
        .await
        .map_err(|e| e.to_string())?;
    let pairing = LinkState::Pairing {
        code: start.user_code.clone(),
        approve_url: start.verification_uri.clone(),
    };
    {
        let mut inner = state.redeems.lock();
        if let Some(task) = inner.twitch_task.take() {
            task.abort();
        }
        inner.settings.twitch_client_id = Some(client_id.trim().to_owned());
        state
            .redeems
            .save_settings(&inner)
            .map_err(|e| e.to_string())?;
    }
    state.redeems.twitch_state.send_replace(pairing.clone());
    let task_state = state.clone();
    // The lock is held while spawning so the handle is stored before the task can use it.
    let mut inner = state.redeems.lock();
    let task = tokio::spawn(async move {
        match client.wait_for_sign_in(&start).await {
            Ok(tokens) => {
                save_twitch_tokens(&task_state, &tokens);
                info!("Twitch: signed in");
                run_twitch(&task_state, client, tokens);
            }
            Err(e) => {
                let reason = match e {
                    fluxtuber_redeems::link::LinkError::Refused(r) => r,
                    other => other.to_string(),
                };
                task_state
                    .redeems
                    .twitch_state
                    .send_replace(LinkState::NeedsSetup { reason });
            }
        }
    });
    replace_task(&mut inner.twitch_task, task.abort_handle());
    drop(inner);
    Ok(pairing)
}

pub(super) fn save_twitch_tokens(state: &AppState, tokens: &Tokens) {
    let mut inner = state.redeems.lock();
    inner.secrets.twitch = Some(tokens.clone());
    if let Err(e) = state.redeems.save_secrets(&inner) {
        warn!("cannot save the Twitch tokens: {e}");
    }
}

pub(super) fn run_twitch(state: &Arc<AppState>, client: Twitch, tokens: Tokens) {
    let sender = state.redeems.sender.clone();
    let link = state.redeems.twitch_state.clone();
    let saver = state.clone();
    let mut inner = state.redeems.lock();
    let task = tokio::spawn(async move {
        client
            .run(tokens, move |t| save_twitch_tokens(&saver, t), sender, link)
            .await;
    });
    replace_task(&mut inner.twitch_task, task.abort_handle());
}
