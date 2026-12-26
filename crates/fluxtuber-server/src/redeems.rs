//! Redeems on the server: saved rules and connections, and the task that turns redemptions
//! into effects on the overlay.
//!
//! Files in the data folder:
//!
//! ```text
//! redeems.json   rules, the SyrnykCast address and the Twitch client id (no secrets)
//! secrets.json   SyrnykCast token and Twitch tokens, readable only by the owner (mode 600)
//! ```

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use fluxtuber_redeems::link::LinkState;
use fluxtuber_redeems::syrnykcast::SyrnykCast;
use fluxtuber_redeems::twitch::{Endpoints, Tokens, Twitch};
use fluxtuber_redeems::{Dispatcher, OnStream, Outcome, Redemption, Rule, Source};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio::task::AbortHandle;
use tracing::{info, warn};

use crate::costume_choice::{self, CostumeChoices};
use crate::http::AppState;
use crate::library::{LibraryError, valid_fluxer_id};
use crate::store::{read_json, write_json};

mod costumes;
pub(crate) mod moods;
mod timers;

/// Redemptions waiting for the dispatcher. Effects are quick to decide, so a small queue is
/// plenty; when it is full the platform client simply waits.
const QUEUE: usize = 64;
/// Lines kept in the "recent redeems" list on the control page.
const LOG_LINES: usize = 20;

/// Settings without secrets, kept in `redeems.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Rules in the order they are checked.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// SyrnykCast site address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syrnykcast_url: Option<String>,
    /// Client id of the streamer's Twitch app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twitch_client_id: Option<String>,
    /// Costumes picked per person for effects that put one on (SPEC §6.4).
    #[serde(default, skip_serializing_if = "CostumeChoices::is_empty")]
    pub costume_overrides: CostumeChoices,
}

/// Tokens, kept in `secrets.json` with owner-only permissions and never sent to a browser.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Secrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    syrnykcast_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    twitch: Option<Tokens>,
}

/// One line of the recent-redeems list.
#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    /// Unix milliseconds.
    pub at: i64,
    /// Platform.
    pub source: Source,
    /// Reward title.
    pub reward: String,
    /// For anything but a reward: `follow`, `subscribe`, `gift`, `cheer`, `raid` or `timer`, with
    /// how many subscriptions, bits or viewers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<u32>,
    /// Viewer name.
    pub viewer: String,
    /// What happened.
    pub outcome: Outcome,
}

#[derive(Debug, Default)]
struct Inner {
    settings: Settings,
    secrets: Secrets,
    dispatcher: Dispatcher,
    log: VecDeque<LogEntry>,
    syrnykcast_task: Option<AbortHandle>,
    twitch_task: Option<AbortHandle>,
}

/// Redeem rules, connections and recent history.
#[derive(Debug)]
pub struct Redeems {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Where platform clients put redemptions.
    sender: mpsc::Sender<Redemption>,
    receiver: Mutex<Option<mpsc::Receiver<Redemption>>>,
    syrnykcast_state: watch::Sender<LinkState>,
    twitch_state: watch::Sender<LinkState>,
    twitch_endpoints: Endpoints,
    /// The streamer's own effects, next to the built-ins.
    pub effects: crate::effects_lib::EffectLibrary,
}

/// Puts a new task in a slot and stops the old one, unless the old one is the task running
/// this code (a pairing task that goes on to start the connection).
fn replace_task(slot: &mut Option<AbortHandle>, new: AbortHandle) {
    if let Some(old) = slot.replace(new)
        && Some(old.id()) != tokio::task::try_id()
    {
        old.abort();
    }
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl Redeems {
    /// Reads the saved rules and tokens. Connections start with [`start`].
    pub fn open(dir: &Path, twitch_endpoints: Endpoints) -> Result<Self, LibraryError> {
        let settings: Settings = read_json(&dir.join("redeems.json"))?;
        let secrets: Secrets = read_json(&dir.join("secrets.json"))?;
        let (sender, receiver) = mpsc::channel(QUEUE);
        Ok(Self {
            dir: dir.to_owned(),
            inner: Mutex::new(Inner {
                settings,
                secrets,
                ..Inner::default()
            }),
            sender,
            receiver: Mutex::new(Some(receiver)),
            syrnykcast_state: watch::channel(LinkState::Off).0,
            twitch_state: watch::channel(LinkState::Off).0,
            twitch_endpoints,
            effects: crate::effects_lib::EffectLibrary::open(&dir.join("effects"))?,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Rules, connection states and recent redeems for the control page.
    pub fn view(&self) -> serde_json::Value {
        let inner = self.lock();
        serde_json::json!({
            "rules": inner.settings.rules,
            "effects": self.effects.list(),
            "syrnykcast": {
                "url": inner.settings.syrnykcast_url,
                "link": *self.syrnykcast_state.borrow(),
            },
            "twitch": {
                "client_id": inner.settings.twitch_client_id,
                "link": *self.twitch_state.borrow(),
                // Rules for follows, subscriptions or bits that this sign-in may not hear.
                "sign_in_again": inner.secrets.twitch.as_ref().is_some_and(|t| {
                    fluxtuber_redeems::twitch::needs_sign_in_again(&inner.settings.rules, &t.scopes)
                }),
            },
            "log": inner.log,
            "costume_overrides": inner.settings.costume_overrides,
        })
    }

    /// Ids of the rules that play this effect.
    pub fn rules_using(&self, effect: &str) -> Vec<String> {
        self.lock()
            .settings
            .rules
            .iter()
            .filter(|r| r.effect.as_str() == effect)
            .map(|r| r.id.clone())
            .collect()
    }

    /// The rule with this id.
    pub fn rule(&self, id: &str) -> Option<Rule> {
        self.lock()
            .settings
            .rules
            .iter()
            .find(|r| r.id == id)
            .cloned()
    }

    /// Replaces all rules. New rules get ids; every rule is checked first.
    pub fn set_rules(&self, mut rules: Vec<Rule>) -> Result<Vec<Rule>, LibraryError> {
        if rules.len() > fluxtuber_redeems::rules::MAX_RULES {
            return Err(LibraryError::Invalid("too many rules".into()));
        }
        for rule in &mut rules {
            rule.validate(valid_fluxer_id)
                .map_err(LibraryError::Invalid)?;
            if !rule.effect.is_none() && !self.effects.knows(rule.effect.as_str()) {
                return Err(LibraryError::Invalid(format!(
                    "unknown effect {}",
                    rule.effect
                )));
            }
            rule.reward = rule.reward.trim().to_owned();
        }
        let mut inner = self.lock();
        let mut next = 1;
        for i in 0..rules.len() {
            if rules[i].id.is_empty() || rules[..i].iter().any(|r| r.id == rules[i].id) {
                while rules.iter().any(|r| r.id == format!("r{next}")) {
                    next += 1;
                }
                rules[i].id = format!("r{next}");
            }
        }
        let mut settings = inner.settings.clone();
        settings.rules = rules.clone();
        write_json(&self.dir.join("redeems.json"), &settings, false)?;
        inner.settings = settings;
        Ok(rules)
    }

    /// Rewrites the Fluxer IDs in rules after the home instance moved; see
    /// [`fluxtuber_fluxer::identity::rehome`].
    pub fn rehome(&self, old_host: &str, new_host: &str) -> Result<(), LibraryError> {
        use fluxtuber_redeems::rules::Target;
        let move_id =
            |id: &mut String| *id = fluxtuber_fluxer::identity::rehome(id, old_host, new_host);
        let mut inner = self.lock();
        let mut settings = inner.settings.clone();
        for rule in &mut settings.rules {
            match &mut rule.target {
                Target::Person { fluxer_user_id } => move_id(fluxer_user_id),
                Target::FromText { fallback: Some(id) } => move_id(id),
                Target::FromText { fallback: None }
                | Target::Everyone
                | Target::Speaking
                | Target::Quiet
                | Target::Random => {}
            }
        }
        settings.costume_overrides = costume_choice::rehomed(&settings.costume_overrides, |id| {
            fluxtuber_fluxer::identity::rehome(id, old_host, new_host)
        });
        if settings != inner.settings {
            write_json(&self.dir.join("redeems.json"), &settings, false)?;
            inner.settings = settings;
        }
        Ok(())
    }

    /// Forgets cooldowns, for the "stop all effects" button.
    pub fn reset_pace(&self) {
        self.lock().dispatcher.reset_pace();
    }

    fn save_settings(&self, inner: &Inner) -> Result<(), LibraryError> {
        write_json(&self.dir.join("redeems.json"), &inner.settings, false)
    }

    fn save_secrets(&self, inner: &Inner) -> Result<(), LibraryError> {
        write_json(&self.dir.join("secrets.json"), &inner.secrets, true)
    }

    /// Stops the SyrnykCast connection and forgets its token.
    pub fn disconnect_syrnykcast(&self) -> Result<(), LibraryError> {
        let mut inner = self.lock();
        if let Some(task) = inner.syrnykcast_task.take() {
            task.abort();
        }
        inner.secrets.syrnykcast_token = None;
        self.syrnykcast_state.send_replace(LinkState::Off);
        self.save_secrets(&inner)
    }

    /// Stops the Twitch connection and forgets its tokens.
    pub fn disconnect_twitch(&self) -> Result<(), LibraryError> {
        let mut inner = self.lock();
        if let Some(task) = inner.twitch_task.take() {
            task.abort();
        }
        inner.secrets.twitch = None;
        self.twitch_state.send_replace(LinkState::Off);
        self.save_secrets(&inner)
    }

    fn remember(&self, redemption: &Redemption, outcome: &Outcome) {
        use fluxtuber_redeems::Happened;
        let (trigger, amount) = match redemption.happened {
            Happened::Reward => (None, None),
            Happened::Follow => (Some("follow"), None),
            Happened::Subscribe => (Some("subscribe"), None),
            Happened::Gift { count } => (Some("gift"), Some(count)),
            Happened::Cheer { bits } => (Some("cheer"), Some(bits)),
            Happened::Raid { viewers } => (Some("raid"), Some(viewers)),
            Happened::Command => (Some("command"), None),
            Happened::Timer => (Some("timer"), None),
        };
        // A timer that found nobody to play on would fill the log every few seconds.
        if redemption.happened == Happened::Timer && matches!(outcome, Outcome::Skipped { .. }) {
            return;
        }
        let mut inner = self.lock();
        // A timer keeps one line, its latest, so it does not push the viewers' rewards out.
        if let Outcome::Fired(fired) = outcome
            && redemption.happened == Happened::Timer
        {
            inner.log.retain(|e| {
                e.trigger != Some("timer")
                    || !matches!(&e.outcome, Outcome::Fired(f) if f.rule_id == fired.rule_id)
            });
        }
        inner.log.push_front(LogEntry {
            at: unix_ms(),
            source: redemption.source,
            reward: redemption.reward_title.clone(),
            trigger,
            amount,
            viewer: redemption.viewer.clone(),
            outcome: outcome.clone(),
        });
        inner.log.truncate(LOG_LINES);
    }
}

/// Starts the dispatcher and reconnects saved platforms. Call once after building the state.
pub fn start(state: &Arc<AppState>) {
    let receiver = state
        .redeems
        .receiver
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    if let Some(receiver) = receiver {
        tokio::spawn(dispatch(state.clone(), receiver));
        tokio::spawn(timers::run(state.clone()));
    }
    let (sc_url, sc_token, tw_id, tw_tokens) = {
        let inner = state.redeems.lock();
        (
            inner.settings.syrnykcast_url.clone(),
            inner.secrets.syrnykcast_token.clone(),
            inner.settings.twitch_client_id.clone(),
            inner.secrets.twitch.clone(),
        )
    };
    if let (Some(url), Some(token)) = (sc_url, sc_token) {
        match SyrnykCast::new(&url) {
            Ok(client) => run_syrnykcast(state, client, token),
            Err(e) => warn!("SyrnykCast address {url:?}: {e}"),
        }
    }
    if let (Some(id), Some(tokens)) = (tw_id, tw_tokens) {
        match Twitch::new(&id, state.redeems.twitch_endpoints.clone()) {
            Ok(client) => run_twitch(state, client, tokens),
            Err(e) => warn!("Twitch client id: {e}"),
        }
    }
}

async fn dispatch(state: Arc<AppState>, mut receiver: mpsc::Receiver<Redemption>) {
    while let Some(redemption) = receiver.recv().await {
        let on_stream: Vec<OnStream> = state
            .library
            .read()
            .await
            .roster()
            .iter()
            .filter(|p| p.visible)
            .map(|p| OnStream {
                fluxer_user_id: p.fluxer_user_id.clone(),
                display_name: p.display_name.clone(),
                speaking: state.hub.is_speaking(&p.fluxer_user_id),
            })
            .collect();
        let outcome = {
            let mut inner = state.redeems.lock();
            let Inner {
                settings,
                dispatcher,
                ..
            } = &mut *inner;
            dispatcher.handle(&settings.rules, &redemption, &on_stream, Instant::now())
        };
        if let Outcome::Fired(fired) = &outcome {
            for target in &fired.targets {
                if let Some(action) = &fired.mood {
                    moods::apply(&state, target, action).await;
                }
                if fired.effect.is_none() {
                    continue;
                }
                let mut play = state.redeems.effects.prepare(
                    &fired.effect,
                    &fired.viewer,
                    &fired.params,
                    None,
                );
                // What the viewer typed, for effect texts with `{input}` (SPEC §3.3).
                play.input = fluxtuber_redeems::dispatch::shorten(&redemption.input, 60);
                state.redeems.play_on(&state.hub, target, play);
            }
            if fired.mark_done && redemption.source == Source::Syrnykcast {
                mark_syrnykcast_done(&state, &redemption.id);
            }
        }
        state.redeems.remember(&redemption, &outcome);
    }
}

/// Applies a rule's expression or toggle change to one person (see `redeems/moods.rs`).
pub async fn apply_mood(
    state: &Arc<AppState>,
    target: &str,
    action: &fluxtuber_redeems::MoodAction,
) {
    moods::apply(state, target, action).await;
}

fn mark_syrnykcast_done(state: &Arc<AppState>, redemption_id: &str) {
    let (url, token) = {
        let inner = state.redeems.lock();
        (
            inner.settings.syrnykcast_url.clone(),
            inner.secrets.syrnykcast_token.clone(),
        )
    };
    let (Some(url), Some(token)) = (url, token) else {
        return;
    };
    let id = redemption_id.to_owned();
    tokio::spawn(async move {
        let result = match SyrnykCast::new(&url) {
            Ok(client) => client.mark_done(&token, &id).await,
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            warn!("SyrnykCast: could not mark {id} done: {e}");
        }
    });
}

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

fn run_syrnykcast(state: &Arc<AppState>, client: SyrnykCast, token: String) {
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

fn save_twitch_tokens(state: &AppState, tokens: &Tokens) {
    let mut inner = state.redeems.lock();
    inner.secrets.twitch = Some(tokens.clone());
    if let Err(e) = state.redeems.save_secrets(&inner) {
        warn!("cannot save the Twitch tokens: {e}");
    }
}

fn run_twitch(state: &Arc<AppState>, client: Twitch, tokens: Tokens) {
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

/// Hands a redemption to the dispatcher as if a platform sent it. Used by tests and tools.
pub fn sender(state: &AppState) -> mpsc::Sender<Redemption> {
    state.redeems.sender.clone()
}
