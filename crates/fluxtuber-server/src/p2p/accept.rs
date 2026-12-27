//! The other side of a collab by key: connections that come in to this room's endpoint.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use iroh::Endpoint;
use tracing::debug;

use crate::http::AppState;
use crate::room::now;

/// Connections taken in a minute from anyone; past this they are turned away until the next
/// minute. A relay can hide where a connection comes from, so the count is for everyone.
const PER_MINUTE: u32 = 30;
/// Connections at once.
const AT_ONCE: u32 = 20;

/// Takes connections until the endpoint closes.
pub async fn run(state: Arc<AppState>, endpoint: Endpoint) {
    let minute = Arc::new(AtomicU64::new(0));
    let count = Arc::new(AtomicU32::new(0));
    let open = Arc::new(AtomicU32::new(0));
    while let Some(incoming) = endpoint.accept().await {
        let this_minute = now() / 60;
        if minute.swap(this_minute, Ordering::Relaxed) != this_minute {
            count.store(0, Ordering::Relaxed);
        }
        if count.fetch_add(1, Ordering::Relaxed) >= PER_MINUTE
            || open.load(Ordering::Relaxed) >= AT_ONCE
        {
            incoming.refuse();
            continue;
        }
        let state = state.clone();
        let open = open.clone();
        let ours = *endpoint.id().as_bytes();
        open.fetch_add(1, Ordering::Relaxed);
        tokio::spawn(async move {
            match incoming.await {
                Ok(connection) => {
                    if let Ok((send, recv)) = connection.accept_bi().await {
                        let pipe = crate::federation::quic_pipe(connection, send, recv);
                        crate::federation::serve(pipe, &state, Some(ours)).await;
                    }
                }
                Err(e) => debug!("a connection by key did not come up: {e}"),
            }
            open.fetch_sub(1, Ordering::Relaxed);
        });
    }
}
