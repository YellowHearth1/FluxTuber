//! The Fluxer bot on the server: saved settings, the bot token, and the one overlay that
//! listens to voice.
//!
//! Files in the data folder:
//!
//! ```text
//! fluxer.json          instance, hand-typed gateway address, the person to follow (no secrets)
//! fluxer-secrets.json  bot token and the overlay's voice key, owner-only (mode 600)
//! ```
//!
//! The LiveKit grant lets its holder listen to the voice channel, so it goes only to an overlay
//! that knows the voice key, and only to one at a time (the voice lease). That overlay reports
//! who speaks; every overlay then animates from the usual event stream.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use fluxtuber_fluxer::discovery::{DEFAULT_INSTANCE, check_gateway_url, normalize_instance};
use fluxtuber_fluxer::identity::{PersonId, host_of};
use fluxtuber_fluxer::protocol::clean_token;
use fluxtuber_fluxer::{Bot, BotCommand, BotConfig, VoiceView};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, watch};
use tracing::info;

use crate::library::LibraryError;
use crate::store::{random_hex, read_json, same_secret, write_json};

/// Bytes of randomness in the overlay's voice key.
const VOICE_KEY_BYTES: usize = 16;
/// The overlay may ask for a fresh grant this often at most.
const REGRANT_PAUSE: Duration = Duration::from_secs(20);

/// Permissions the bot asks for when it is added to a community: View Channel and Connect.
pub const BOT_PERMISSIONS: u64 = 1_049_600;

/// The web app page that adds the bot to a community. A bot token is
/// `<application_id>.<secret>`, so the public application id can be read from it; the secret
/// never leaves this function.
pub fn invite_url(webapp: Option<&str>, token: Option<&str>) -> Option<String> {
    let app_id = token?.split_once('.')?.0;
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}/oauth2/authorize?client_id={app_id}&scope=bot&permissions={BOT_PERMISSIONS}",
        webapp?.trim_end_matches('/')
    ))
}

/// Settings without secrets, kept in `fluxer.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Instance address for discovery; empty means the official one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    /// Gateway address typed by hand ("Вручну"), used instead of discovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_url: Option<String>,
    /// Fluxer ID of the streamer the bot follows into voice, on the home instance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<String>,
    /// Reserved for more instances, each with its own bot (ARCHITECTURE §10). This version
    /// runs only the home instance above, and keeps these entries as they are so a file from
    /// a newer FluxTuber loses nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_instances: Vec<serde_json::Value>,
}

impl Settings {
    /// Host of the home instance, such as `fluxer.app`. A bare Fluxer ID means someone there.
    pub fn home_host(&self) -> String {
        let base = self.instance.as_deref().unwrap_or(DEFAULT_INSTANCE);
        host_of(base).unwrap_or_else(|| "fluxer.app".to_owned())
    }
}

/// The home instance changed from one host to another; stored IDs need [`rehome`].
///
/// [`rehome`]: fluxtuber_fluxer::identity::rehome
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeMoved {
    /// Host before the change.
    pub from: String,
    /// Host after the change.
    pub to: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Secrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    /// The client secret of the bot's application, for guests signing in with Fluxer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    oauth_secret: Option<String>,
    #[serde(default)]
    voice_key: String,
}

#[derive(Debug, Default)]
struct Inner {
    settings: Settings,
    secrets: Secrets,
    bot: Option<Bot>,
    last_regrant: Option<Instant>,
}

/// The bot, its settings and the voice lease.
#[derive(Debug)]
pub struct Fluxer {
    dir: PathBuf,
    inner: Mutex<Inner>,
    view: watch::Sender<VoiceView>,
    lease: Mutex<Option<u64>>,
    lease_freed: Notify,
    next_listener: AtomicU64,
}

impl Fluxer {
    /// Reads the saved settings and makes a voice key on first use. The bot starts with
    /// [`Fluxer::start`].
    pub fn open(dir: &Path) -> Result<Self, LibraryError> {
        let settings: Settings = read_json(&dir.join("fluxer.json"))?;
        let mut secrets: Secrets = read_json(&dir.join("fluxer-secrets.json"))?;
        if secrets.voice_key.is_empty() {
            secrets.voice_key = random_hex(VOICE_KEY_BYTES)?;
            write_json(&dir.join("fluxer-secrets.json"), &secrets, true)?;
        }
        Ok(Self {
            dir: dir.to_owned(),
            inner: Mutex::new(Inner {
                settings,
                secrets,
                ..Inner::default()
            }),
            view: watch::channel(VoiceView::default()).0,
            lease: Mutex::new(None),
            lease_freed: Notify::new(),
            next_listener: AtomicU64::new(1),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Starts the bot if a token is saved. Must run inside the server's runtime.
    pub fn start(&self) {
        let mut inner = self.lock();
        self.restart(&mut inner);
    }

    fn restart(&self, inner: &mut Inner) {
        // Dropping the old bot closes its command channel; it says goodbye to the gateway,
        // which takes it out of voice at once.
        inner.bot = None;
        let Some(token) = inner.secrets.token.clone() else {
            self.view.send_replace(VoiceView::default());
            return;
        };
        let config = BotConfig {
            instance: inner.settings.instance.clone().unwrap_or_default(),
            gateway_url: inner.settings.gateway_url.clone(),
            token,
        };
        info!("starting the Fluxer bot");
        inner.bot = Some(fluxtuber_fluxer::start(
            config,
            inner.settings.follow.clone(),
            self.view.clone(),
        ));
    }

    fn save_settings(&self, inner: &Inner) -> Result<(), LibraryError> {
        write_json(&self.dir.join("fluxer.json"), &inner.settings, false)
    }

    fn save_secrets(&self, inner: &Inner) -> Result<(), LibraryError> {
        write_json(&self.dir.join("fluxer-secrets.json"), &inner.secrets, true)
    }

    /// Saves a bot token and (re)starts the bot.
    pub fn set_token(&self, token: &str) -> Result<(), LibraryError> {
        let token = clean_token(token).ok_or_else(|| LibraryError::Invalid("bad_token".into()))?;
        let mut inner = self.lock();
        inner.secrets.token = Some(token);
        self.save_secrets(&inner)?;
        self.restart(&mut inner);
        Ok(())
    }

    /// Stops the bot and forgets its token.
    pub fn forget_token(&self) -> Result<(), LibraryError> {
        let mut inner = self.lock();
        inner.secrets.token = None;
        self.save_secrets(&inner)?;
        self.restart(&mut inner);
        Ok(())
    }

    /// Keeps the application's client secret for sign-in with Fluxer, or forgets it.
    pub fn set_oauth_secret(&self, secret: Option<&str>) -> Result<(), LibraryError> {
        let secret = match secret.map(str::trim) {
            Some(s) if (8..=200).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic()) => {
                Some(s.to_owned())
            }
            Some(_) => return Err(LibraryError::Invalid("bad_secret".into())),
            None => None,
        };
        let mut inner = self.lock();
        inner.secrets.oauth_secret = secret;
        self.save_secrets(&inner)
    }

    /// Whether the client secret for sign-in with Fluxer is kept.
    pub fn has_oauth_secret(&self) -> bool {
        self.lock().secrets.oauth_secret.is_some()
    }

    /// What sign-in with Fluxer needs: the home instance, the application id (from the bot
    /// token) and the client secret. `None` until both are set.
    pub fn oauth(&self) -> Option<(String, String, String)> {
        let inner = self.lock();
        let app_id = inner
            .secrets
            .token
            .as_deref()?
            .split_once('.')?
            .0
            .to_owned();
        let secret = inner.secrets.oauth_secret.clone()?;
        let instance = inner
            .settings
            .instance
            .clone()
            .unwrap_or_else(|| fluxtuber_fluxer::discovery::DEFAULT_INSTANCE.to_owned());
        (!app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit()))
            .then_some((instance, app_id, secret))
    }

    /// What reading a community's member list needs: the home instance and the bot token.
    /// `None` without a token. The token never leaves the server.
    pub fn member_list_access(&self) -> Option<(String, String)> {
        let inner = self.lock();
        let token = inner.secrets.token.clone()?;
        let instance = inner
            .settings
            .instance
            .clone()
            .unwrap_or_else(|| fluxtuber_fluxer::discovery::DEFAULT_INSTANCE.to_owned());
        Some((instance, token))
    }

    /// Whether the bot is in the community `id`.
    pub fn in_community(&self, id: &str) -> bool {
        self.view.borrow().communities.iter().any(|c| c.id == id)
    }

    /// Host of the home instance; see [`Settings::home_host`].
    pub fn home_host(&self) -> String {
        self.lock().settings.home_host()
    }

    /// The stored form of a Fluxer ID typed or sent by anyone: short for the home instance,
    /// full for any other. `None` when it is not a Fluxer ID.
    /// The full form `id@host` of a stored or typed Fluxer ID, the same on every instance.
    pub fn full_id(&self, id: &str) -> Option<String> {
        let person = PersonId::parse(id.trim())?;
        Some(match person.instance() {
            Some(_) => person.to_string(),
            None => format!("{}@{}", person.user(), self.home_host()),
        })
    }

    pub fn stored_id(&self, id: &str) -> Option<String> {
        PersonId::parse(id.trim()).map(|p| p.stored(&self.home_host()))
    }

    /// Changes where the bot connects and restarts it. When the home instance moved to another
    /// host, returns both hosts so the caller can rewrite stored IDs; the person to follow is
    /// cleared then, because it was an account on the old instance.
    pub fn set_address(
        &self,
        instance: Option<&str>,
        gateway_url: Option<&str>,
    ) -> Result<Option<HomeMoved>, LibraryError> {
        let instance = match instance.map(str::trim).filter(|s| !s.is_empty()) {
            Some(i) => Some(
                normalize_instance(i).map_err(|_| LibraryError::Invalid("bad_address".into()))?,
            ),
            None => None,
        };
        let gateway_url = match gateway_url.map(str::trim).filter(|s| !s.is_empty()) {
            Some(g) => Some(
                check_gateway_url(g).map_err(|_| LibraryError::Invalid("bad_gateway".into()))?,
            ),
            None => None,
        };
        let mut inner = self.lock();
        let from = inner.settings.home_host();
        inner.settings.instance = instance;
        inner.settings.gateway_url = gateway_url;
        let to = inner.settings.home_host();
        let moved = (from != to).then(|| {
            inner.settings.follow = None;
            HomeMoved { from, to }
        });
        self.save_settings(&inner)?;
        self.restart(&mut inner);
        Ok(moved)
    }

    /// Chooses whom the bot follows into voice; `None` keeps it out of voice.
    pub fn set_follow(&self, fluxer_user_id: Option<&str>) -> Result<(), LibraryError> {
        let mut inner = self.lock();
        let home = inner.settings.home_host();
        // The bot sees only its own instance, so the streamer must be there too.
        let follow = match fluxer_user_id {
            Some(id) => match PersonId::parse(id.trim()) {
                Some(p) if p.is_on(&home) => Some(p.user().to_owned()),
                _ => return Err(LibraryError::Invalid("bad_fluxer_id".into())),
            },
            None => None,
        };
        inner.settings.follow = follow.clone();
        self.save_settings(&inner)?;
        if let Some(bot) = &inner.bot {
            // A full queue means the bot is busy reconnecting; it reads the setting on restart.
            if bot.commands.try_send(BotCommand::Follow(follow)).is_err() {
                self.restart(&mut inner);
            }
        }
        Ok(())
    }

    /// Everything the settings window and the control page show. Never holds a secret except
    /// the voice key, which the owner needs for the OBS address.
    pub fn view(&self) -> serde_json::Value {
        let inner = self.lock();
        let view = self.view.borrow();
        serde_json::json!({
            "has_token": inner.secrets.token.is_some(),
            "has_oauth_secret": inner.secrets.oauth_secret.is_some(),
            "instance": inner.settings.instance,
            "home_host": inner.settings.home_host(),
            "gateway_url": inner.settings.gateway_url,
            "follow": inner.settings.follow,
            "voice_key": inner.secrets.voice_key,
            "invite_url": invite_url(view.webapp.as_deref(), inner.secrets.token.as_deref()),
            "bot": *view,
            "listening": self.lease.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
        })
    }

    /// Whether `key` is the overlay's voice key.
    pub fn check_key(&self, key: &str) -> bool {
        let inner = self.lock();
        !inner.secrets.voice_key.is_empty() && same_secret(key, &inner.secrets.voice_key)
    }

    /// Bot state changes, for the listening overlay.
    pub fn subscribe(&self) -> watch::Receiver<VoiceView> {
        self.view.subscribe()
    }

    /// The bot's own Fluxer ID, once it signed in.
    pub fn bot_user_id(&self) -> Option<String> {
        self.view.borrow().bot_user_id.clone()
    }

    /// Asks the bot for a fresh grant after the overlay lost LiveKit, at most every
    /// [`REGRANT_PAUSE`].
    pub fn regrant(&self) {
        let mut inner = self.lock();
        let now = Instant::now();
        if inner
            .last_regrant
            .is_some_and(|at| now.duration_since(at) < REGRANT_PAUSE)
        {
            return;
        }
        inner.last_regrant = Some(now);
        if let Some(bot) = &inner.bot {
            let _ = bot.commands.try_send(BotCommand::Regrant);
        }
    }

    /// A number for a new listening overlay.
    pub fn new_listener(&self) -> u64 {
        self.next_listener.fetch_add(1, Ordering::Relaxed)
    }

    /// Takes the voice lease if it is free. Returns whether `listener` holds it now.
    pub fn take_lease(&self, listener: u64) -> bool {
        let mut lease = self.lease.lock().unwrap_or_else(|p| p.into_inner());
        match *lease {
            Some(holder) => holder == listener,
            None => {
                *lease = Some(listener);
                true
            }
        }
    }

    /// Gives the lease back and wakes the overlays waiting for it.
    pub fn release_lease(&self, listener: u64) {
        let mut lease = self.lease.lock().unwrap_or_else(|p| p.into_inner());
        if *lease == Some(listener) {
            *lease = None;
            self.lease_freed.notify_waiters();
        }
    }

    /// Resolves when the lease may have become free.
    pub fn lease_freed(&self) -> &Notify {
        &self.lease_freed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_link_carries_only_the_application_id() {
        assert_eq!(
            invite_url(Some("https://web.example/"), Some("1234.s3cret")).as_deref(),
            Some(
                "https://web.example/oauth2/authorize?client_id=1234&scope=bot&permissions=1049600"
            )
        );
        assert_eq!(invite_url(None, Some("1234.s3cret")), None);
        assert_eq!(invite_url(Some("https://w"), Some("no-dot")), None);
        assert_eq!(invite_url(Some("https://w"), Some("ab.c")), None);
        assert_eq!(invite_url(Some("https://w"), None), None);
    }

    #[test]
    fn home_host_follows_the_instance_setting() {
        let mut s = Settings::default();
        assert_eq!(s.home_host(), "fluxer.app");
        s.instance = Some("https://Chat.Example.org:8443/".into());
        assert_eq!(s.home_host(), "chat.example.org:8443");
    }

    #[test]
    fn settings_from_newer_versions_keep_their_extra_instances() {
        let text = r#"{"follow":"1","other_instances":[{"instance":"https://b.org"}]}"#;
        let s: Settings = serde_json::from_str(text).expect("reads");
        assert_eq!(s.other_instances.len(), 1);
        let back = serde_json::to_string(&s).expect("writes");
        assert!(back.contains("b.org"));
        let old: Settings = serde_json::from_str(r#"{"follow":"1"}"#).expect("old file reads");
        assert!(old.other_instances.is_empty());
    }
}
