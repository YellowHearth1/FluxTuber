//! Collabs by key, with no domain (docs/instance-voice/CONNECTIVITY.md §3.2): one iroh endpoint
//! per server, under its own key in `iroh-key.json`. It finds the other room by that key, goes
//! through home routers when it can, and through a relay that passes on what it can not read when
//! it can not.
//!
//! The endpoint starts only once the host made or pasted a link by key, so a FluxTuber that never
//! uses one opens no socket and tells no relay its address.

mod accept;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fluxtuber_room::key_link::{self, P2pAddr};
use iroh::endpoint::{BindOpts, presets};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, SecretKey, TransportAddr, Watcher as _};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::http::AppState;
use crate::library::LibraryError;
use crate::store::{random_bytes, read_json, write_json};

/// What both sides of a collab by key speak.
pub const ALPN: &[u8] = b"fluxtuber/fed/1";
/// The UDP port asked for first, so a forwarded port on the router stays the same.
pub const DEFAULT_PORT: u16 = 7880;
/// How long a dial may take.
const DIAL: Duration = Duration::from_secs(20);
/// How long a new link waits for the relay to answer.
const ONLINE: Duration = Duration::from_secs(5);

/// Which relays the endpoint may use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// No connection by key at all.
    Off,
    /// Only straight from one computer to the other.
    Direct,
    /// n0's public relays: they see both IP addresses, never what is sent.
    #[default]
    Public,
    /// The host's own relay.
    Own,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mode: Mode,
    /// The own relay's address, for [`Mode::Own`].
    pub relay: String,
    /// The UDP port; 0 for any. When it is taken, any free one is used.
    pub port: u16,
    /// Addresses friends try first, like a forwarded port under a dynamic DNS name.
    pub hints: Vec<String>,
    /// A link by key was made or pasted here once, so the endpoint starts with the server.
    pub used: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Public,
            relay: String::new(),
            port: DEFAULT_PORT,
            hints: Vec::new(),
            used: false,
        }
    }
}

/// Why the settings were not taken.
pub fn check(settings: &Settings) -> Result<(), &'static str> {
    if settings.mode == Mode::Own
        && settings
            .relay
            .strip_prefix("https://")
            .is_none_or(|r| r.is_empty() || settings.relay.parse::<RelayUrl>().is_err())
    {
        return Err("bad_relay");
    }
    if settings.hints.len() > key_link::MAX_ADDRS - 2 {
        return Err("too_many_hints");
    }
    let probe = P2pAddr {
        id: key_link::hex(&[0; 32]),
        relay: None,
        addrs: settings.hints.clone(),
    };
    if !probe.is_valid() {
        return Err("bad_hint");
    }
    Ok(())
}

#[derive(Default, Serialize, Deserialize)]
struct SavedKey {
    #[serde(default)]
    secret: String,
}

/// The endpoint, its settings and its key.
pub struct P2p {
    dir: Option<PathBuf>,
    /// Where tests bind instead of every address.
    listen: Option<SocketAddr>,
    settings: Mutex<Settings>,
    endpoint: Mutex<Option<Endpoint>>,
    /// Serialises starts, so two at once do not bind twice.
    starting: tokio::sync::Mutex<()>,
}

/// Off and without a folder: tests that do not use it, and a server without a data folder.
impl Default for P2p {
    fn default() -> Self {
        Self {
            dir: None,
            listen: None,
            settings: Mutex::new(Settings {
                mode: Mode::Off,
                ..Settings::default()
            }),
            endpoint: Mutex::default(),
            starting: tokio::sync::Mutex::new(()),
        }
    }
}

impl std::fmt::Debug for P2p {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("P2p")
            .field("settings", &self.settings())
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl P2p {
    /// Reads the saved settings from the data folder; `listen` binds one address instead of
    /// every one (tests).
    pub fn open(dir: &Path, listen: Option<SocketAddr>) -> Result<Self, LibraryError> {
        let settings: Settings = read_json(&dir.join("p2p.json"))?;
        Ok(Self {
            dir: Some(dir.to_owned()),
            listen,
            settings: Mutex::new(settings),
            endpoint: Mutex::default(),
            starting: tokio::sync::Mutex::new(()),
        })
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Saves new settings; the caller restarts the endpoint ([`restart`]).
    pub fn set(&self, settings: Settings) -> Result<(), LibraryError> {
        if let Some(dir) = &self.dir {
            write_json(&dir.join("p2p.json"), &settings, false)?;
        }
        *lock(&self.settings) = settings;
        Ok(())
    }

    pub fn endpoint(&self) -> Option<Endpoint> {
        lock(&self.endpoint).clone()
    }

    fn secret(&self) -> Result<SecretKey, LibraryError> {
        let Some(dir) = &self.dir else {
            return Ok(SecretKey::generate());
        };
        let path = dir.join("iroh-key.json");
        let saved: SavedKey = read_json(&path)?;
        if let Some(bytes) = key_link::hex32(&saved.secret) {
            return Ok(SecretKey::from_bytes(&bytes));
        }
        let bytes: [u8; 32] = random_bytes(32)?
            .try_into()
            .map_err(|_| LibraryError::Invalid("no random".into()))?;
        write_json(
            &path,
            &SavedKey {
                secret: key_link::hex(&bytes),
            },
            true,
        )?;
        Ok(SecretKey::from_bytes(&bytes))
    }

    /// Where this room is found by its key, for a link by key; `None` while off.
    pub fn card(&self) -> Option<P2pAddr> {
        let endpoint = self.endpoint()?;
        let settings = self.settings();
        let addr = endpoint.addr();
        // A link carries only an https relay: a plain one is for a relay on this computer.
        let relay = addr.addrs.iter().find_map(|a| match a {
            TransportAddr::Relay(url) if url.scheme() == "https" => Some(url.to_string()),
            _ => None,
        });
        let mut addrs = settings.hints.clone();
        for a in &addr.addrs {
            if let TransportAddr::Ip(ip) = a
                && addrs.len() < key_link::MAX_ADDRS
            {
                addrs.push(ip.to_string());
            }
        }
        Some(P2pAddr {
            id: key_link::hex(endpoint.id().as_bytes()),
            relay,
            addrs,
        })
    }
}

fn relay_mode(settings: &Settings) -> RelayMode {
    match settings.mode {
        Mode::Off | Mode::Direct => RelayMode::Disabled,
        Mode::Public => RelayMode::Default,
        Mode::Own => settings
            .relay
            .parse::<RelayUrl>()
            .map_or(RelayMode::Disabled, |url| RelayMode::Custom(url.into())),
    }
}

async fn bind(p2p: &P2p, settings: &Settings) -> Result<Endpoint, String> {
    let secret = p2p.secret().map_err(|e| e.to_string())?;
    let build = |port: u16| -> Result<_, String> {
        let builder = Endpoint::builder(presets::Minimal)
            .secret_key(secret.clone())
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(relay_mode(settings));
        let bad = |e: iroh::endpoint::InvalidSocketAddr| e.to_string();
        match p2p.listen {
            Some(at) => builder.bind_addr(at).map_err(bad),
            // IPv6 may be missing on the computer; IPv4 then does on its own.
            None => builder
                .bind_addr(SocketAddr::from(([0, 0, 0, 0], port)))
                .map_err(bad)?
                .bind_addr_with_opts(
                    SocketAddr::from(([0u16; 8], port)),
                    BindOpts::default().set_is_required(false),
                )
                .map_err(bad),
        }
    };
    match build(settings.port)?.bind().await {
        Ok(endpoint) => Ok(endpoint),
        Err(e) if settings.port != 0 && p2p.listen.is_none() => {
            warn!(
                "UDP port {} for collabs by key is taken ({e}); any free port is used",
                settings.port
            );
            build(0)?.bind().await.map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Starts the endpoint when it is on and not running yet; whether it runs afterwards.
pub async fn ensure(state: &Arc<AppState>) -> bool {
    let p2p = &state.p2p;
    let _one = p2p.starting.lock().await;
    if p2p.endpoint().is_some() {
        return true;
    }
    let settings = p2p.settings();
    if settings.mode == Mode::Off {
        return false;
    }
    match bind(p2p, &settings).await {
        Ok(endpoint) => {
            info!("collabs by key listen on {:?}", endpoint.bound_sockets());
            *lock(&p2p.endpoint) = Some(endpoint.clone());
            tokio::spawn(accept::run(state.clone(), endpoint));
            true
        }
        Err(e) => {
            warn!("collabs by key can not start: {e}");
            false
        }
    }
}

/// At start: the endpoint runs when a link by key was used before.
pub async fn start(state: &Arc<AppState>) {
    if state.p2p.settings().used {
        ensure(state).await;
    }
}

/// Marks that a link by key is in use and starts the endpoint.
pub async fn use_it(state: &Arc<AppState>) -> Result<(), &'static str> {
    let mut settings = state.p2p.settings();
    if settings.mode == Mode::Off {
        return Err("p2p_off");
    }
    if !settings.used {
        settings.used = true;
        state.p2p.set(settings).map_err(|_| "server")?;
    }
    if ensure(state).await {
        Ok(())
    } else {
        Err("p2p_failed")
    }
}

/// Stops the endpoint and starts it again with the settings as they are now; links by key
/// connect again on their own.
pub async fn restart(state: &Arc<AppState>) {
    let old = lock(&state.p2p.endpoint).take();
    if let Some(endpoint) = old {
        endpoint.close().await;
    }
    start(state).await;
    // A dialler that found the connection off has stopped; links by key start again.
    crate::federation::redial_by_key(state);
}

/// Where this room is found, for a new link by key: waits a few seconds for the relay first,
/// so the link carries it.
pub async fn card_for_link(state: &AppState) -> Option<P2pAddr> {
    let endpoint = state.p2p.endpoint()?;
    let settings = state.p2p.settings();
    if matches!(settings.mode, Mode::Public | Mode::Own) {
        let _ = tokio::time::timeout(ONLINE, endpoint.online()).await;
    }
    let mut card = state.p2p.card()?;
    // An own relay is known even before it answers.
    if card.relay.is_none() && settings.mode == Mode::Own {
        card.relay = Some(settings.relay.clone());
    }
    Some(card)
}

/// What the window shows.
#[derive(Debug, Serialize)]
pub struct Status {
    pub running: bool,
    /// This room's direct-connection key, while running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The relay it is reachable through, once connected to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    pub relay_connected: bool,
    pub addrs: Vec<String>,
}

pub fn status(p2p: &P2p) -> Status {
    let Some(endpoint) = p2p.endpoint() else {
        return Status {
            running: false,
            id: None,
            relay: None,
            relay_connected: false,
            addrs: Vec::new(),
        };
    };
    let relays = endpoint.home_relay_status().get();
    let card = p2p.card();
    Status {
        running: true,
        id: card.as_ref().map(|c| c.id.clone()),
        relay: relays.first().map(|r| r.url().to_string()),
        relay_connected: relays.iter().any(|r| r.is_connected()),
        addrs: card.map(|c| c.addrs).unwrap_or_default(),
    }
}

/// Dials the room at `to`; the connection and the other side's key, checked by the connection.
pub async fn dial(
    state: &Arc<AppState>,
    to: &P2pAddr,
) -> Result<(iroh::endpoint::Connection, [u8; 32]), &'static str> {
    if !ensure(state).await {
        return Err("p2p_off");
    }
    let endpoint = state.p2p.endpoint().ok_or("p2p_off")?;
    let id = to.id_bytes().ok_or("bad_link")?;
    let key = iroh::EndpointId::from_bytes(&id).map_err(|_| "bad_link")?;
    let mut addrs = std::collections::BTreeSet::new();
    if let Some(url) = to.relay.as_deref().and_then(|r| r.parse::<RelayUrl>().ok()) {
        addrs.insert(TransportAddr::Relay(url));
    }
    for hint in &to.addrs {
        // A name is looked up each time, so a changed home address is found.
        if let Ok(found) = tokio::net::lookup_host(hint.as_str()).await {
            addrs.extend(found.take(4).map(TransportAddr::Ip));
        }
    }
    let target = EndpointAddr { id: key, addrs };
    let connection = tokio::time::timeout(DIAL, endpoint.connect(target, ALPN))
        .await
        .map_err(|_| "unreachable")?
        .map_err(|_| "unreachable")?;
    Ok((connection, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_checked_before_they_are_kept() {
        let ok = Settings::default();
        assert_eq!(
            ok.mode,
            Mode::Public,
            "relays are on unless the host turns them off"
        );
        assert_eq!(check(&ok), Ok(()));
        let own = |relay: &str| Settings {
            mode: Mode::Own,
            relay: relay.into(),
            ..Settings::default()
        };
        assert_eq!(check(&own("https://relay.example.org")), Ok(()));
        assert_eq!(check(&own("http://relay.example.org")), Err("bad_relay"));
        assert_eq!(check(&own("")), Err("bad_relay"));
        let hints = |h: &[&str]| Settings {
            hints: h.iter().map(|s| (*s).to_owned()).collect(),
            ..Settings::default()
        };
        assert_eq!(check(&hints(&["tuber.example.net:7880"])), Ok(()));
        assert_eq!(check(&hints(&["tuber.example.net"])), Err("bad_hint"));
        assert_eq!(check(&hints(&["a:1"; 7])), Err("too_many_hints"));
    }

    #[test]
    fn the_relay_mode_follows_the_setting() {
        let with = |mode| Settings {
            mode,
            relay: "https://relay.example.org".into(),
            ..Settings::default()
        };
        assert!(matches!(
            relay_mode(&with(Mode::Direct)),
            RelayMode::Disabled
        ));
        assert!(matches!(
            relay_mode(&with(Mode::Public)),
            RelayMode::Default
        ));
        assert!(matches!(relay_mode(&with(Mode::Own)), RelayMode::Custom(_)));
    }

    #[tokio::test]
    async fn it_binds_on_every_address_with_or_without_ipv6() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p2p = P2p::open(dir.path(), None).expect("open");
        let settings = Settings {
            mode: Mode::Direct,
            port: 0,
            ..Settings::default()
        };
        let endpoint = bind(&p2p, &settings).await.expect("bound");
        assert!(!endpoint.bound_sockets().is_empty());
        // The port asked for is taken: any free one is used.
        let taken = endpoint.bound_sockets()[0].port();
        let again = Settings {
            port: taken,
            ..settings
        };
        let other = bind(&p2p, &again).await.expect("bound elsewhere");
        assert!(other.bound_sockets().iter().all(|s| s.port() != taken));
        other.close().await;
        endpoint.close().await;
    }

    #[test]
    fn the_key_is_made_once_and_kept_private() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p2p = P2p::open(dir.path(), None).expect("open");
        let first = p2p.secret().expect("made").public();
        assert_eq!(p2p.secret().expect("read").public(), first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.path().join("iroh-key.json"))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
