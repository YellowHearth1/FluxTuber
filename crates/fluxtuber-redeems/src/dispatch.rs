//! Turns redemptions into effects: picks the rule, finds the person, keeps the pace sane.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::effect::EffectId;
use crate::rules::{Happened, MAX_COOLDOWN_SECONDS, Rule, Source, Target, Trigger, same_text};

/// Most effects that may start within [`EFFECT_WINDOW`]. A raid that redeems forty tomatoes
/// should not bury the stream; the rest are skipped and the platform keeps them as unfulfilled.
pub const MAX_EFFECTS_PER_WINDOW: usize = 8;
/// See [`MAX_EFFECTS_PER_WINDOW`].
pub const EFFECT_WINDOW: Duration = Duration::from_secs(10);
/// Redemption ids remembered to drop repeats (a reconnect may deliver one twice).
pub const REMEMBERED_REDEMPTIONS: usize = 512;
/// Shortest typed name matched by its beginning ("ol" finds "Olya"). One letter finds too many.
pub const MIN_PREFIX_CHARS: usize = 2;
/// Longest viewer name passed to the overlay.
pub const MAX_VIEWER_NAME_CHARS: usize = 40;

/// A redemption from any platform, reduced to what FluxTuber needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redemption {
    /// Platform.
    pub source: Source,
    /// The platform's id of this redemption.
    pub id: String,
    /// Reward id.
    pub reward_id: String,
    /// Reward title.
    pub reward_title: String,
    /// Viewer's display name.
    pub viewer: String,
    /// Text the viewer typed, empty if none (a cheer's message for cheers).
    pub input: String,
    /// What happened: a reward, or a follow, subscription, gift, cheer or raid.
    pub happened: Happened,
}

/// Someone shown on stream, as far as targeting is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnStream {
    /// Fluxer user ID.
    pub fluxer_user_id: String,
    /// Name the streamer gave them.
    pub display_name: String,
    /// Speaking right now.
    pub speaking: bool,
}

/// An effect to play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fired {
    /// Rule that matched.
    pub rule_id: String,
    /// What plays; empty when the rule only changes the expression or a toggle.
    pub effect: EffectId,
    /// What the rule does to the expression or toggles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mood: Option<crate::rules::MoodAction>,
    /// Fluxer IDs of everyone it plays on.
    pub targets: Vec<String>,
    /// Viewer name, shortened.
    pub viewer: String,
    /// Mark the redemption done on the platform.
    pub mark_done: bool,
    /// The rule's values for the effect's knobs.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub params: std::collections::BTreeMap<String, serde_json::Number>,
}

/// Why nothing played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Skipped {
    /// Already handled.
    Duplicate,
    /// No switched-on rule for this reward.
    NoRule,
    /// The rule's cooldown is still running.
    Cooldown,
    /// This viewer set the rule off a moment ago; others still can.
    ViewerCooldown,
    /// Too many effects in a short time.
    TooMany,
    /// Nobody on stream matched.
    NoTarget,
}

/// Result of one redemption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Outcome {
    /// Something plays.
    Fired(Fired),
    /// Nothing plays.
    Skipped {
        /// Reason.
        reason: Skipped,
    },
}

/// Remembers recent effects for cooldowns, the global pace and repeats.
#[derive(Debug, Default)]
pub struct Dispatcher {
    last_fired: HashMap<String, Instant>,
    /// When each viewer last set each rule off, by rule id and the viewer's name in lower case.
    last_by_viewer: HashMap<(String, String), Instant>,
    recent: VecDeque<Instant>,
    seen_order: VecDeque<(Source, String)>,
    seen: HashSet<(Source, String)>,
    /// State of the dice for [`Target::Random`].
    dice: u64,
}

impl Dispatcher {
    /// A dispatcher with empty memory and dice seeded from the clock.
    pub fn new() -> Self {
        Self {
            dice: clock_seed(),
            ..Self::default()
        }
    }

    /// Decides what a redemption does. `now` is passed in so tests can move time.
    pub fn handle(
        &mut self,
        rules: &[Rule],
        redemption: &Redemption,
        on_stream: &[OnStream],
        now: Instant,
    ) -> Outcome {
        if !self.remember(redemption) {
            return skipped(Skipped::Duplicate);
        }
        let Some(rule) = find_rule(rules, redemption) else {
            return skipped(Skipped::NoRule);
        };
        let cooldown = Duration::from_secs(u64::from(rule.cooldown_seconds));
        if let Some(last) = self.last_fired.get(&rule.id)
            && now.saturating_duration_since(*last) < cooldown
        {
            return skipped(Skipped::Cooldown);
        }
        let viewer_key = (rule.id.clone(), redemption.viewer.trim().to_lowercase());
        let viewer_cooldown = Duration::from_secs(u64::from(rule.viewer_cooldown_seconds));
        if let Some(last) = self.last_by_viewer.get(&viewer_key)
            && now.saturating_duration_since(*last) < viewer_cooldown
        {
            return skipped(Skipped::ViewerCooldown);
        }
        while self
            .recent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= EFFECT_WINDOW)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= MAX_EFFECTS_PER_WINDOW {
            return skipped(Skipped::TooMany);
        }
        let targets = resolve_targets(
            &rule.target,
            &redemption.input,
            on_stream,
            roll(&mut self.dice),
        );
        if targets.is_empty() {
            return skipped(Skipped::NoTarget);
        }
        self.last_fired.insert(rule.id.clone(), now);
        if rule.viewer_cooldown_seconds > 0 {
            // Only cooldowns that can still run are kept, so a long stream does not pile up
            // every viewer it ever saw.
            let longest = Duration::from_secs(u64::from(MAX_COOLDOWN_SECONDS));
            self.last_by_viewer
                .retain(|_, at| now.saturating_duration_since(*at) < longest);
            self.last_by_viewer.insert(viewer_key, now);
        }
        self.recent.push_back(now);
        Outcome::Fired(Fired {
            rule_id: rule.id.clone(),
            effect: rule.effect.clone(),
            mood: rule.mood.clone(),
            targets,
            viewer: shorten(&redemption.viewer, MAX_VIEWER_NAME_CHARS),
            mark_done: rule.mark_done,
            params: rule.params.clone(),
        })
    }

    /// Forgets cooldowns and the pace, for the "stop all effects" button.
    pub fn reset_pace(&mut self) {
        self.last_fired.clear();
        self.last_by_viewer.clear();
        self.recent.clear();
    }

    /// Records the redemption id; `false` if it was seen before.
    fn remember(&mut self, redemption: &Redemption) -> bool {
        let key = (redemption.source, redemption.id.clone());
        if !self.seen.insert(key.clone()) {
            return false;
        }
        self.seen_order.push_back(key);
        if self.seen_order.len() > REMEMBERED_REDEMPTIONS
            && let Some(old) = self.seen_order.pop_front()
        {
            self.seen.remove(&old);
        }
        true
    }
}

fn skipped(reason: Skipped) -> Outcome {
    Outcome::Skipped { reason }
}

/// The first switched-on rule for this platform and reward, or for this follow, subscription,
/// gift, cheer or raid. Of gifts, cheers and raids that several rules answer, the rule with the
/// biggest "at least" wins, so 500 bits can play a bigger effect than 1 bit.
pub fn find_rule<'a>(rules: &'a [Rule], redemption: &Redemption) -> Option<&'a Rule> {
    if redemption.happened == Happened::Timer {
        return rules
            .iter()
            .find(|r| r.enabled && r.trigger.timer().is_some() && r.id == redemption.reward_id);
    }
    let mut fitting = rules.iter().filter(|r| {
        r.enabled
            && r.source.allows(redemption.source)
            && match redemption.happened {
                Happened::Reward => {
                    r.trigger == Trigger::Reward
                        && r.matches_reward(&redemption.reward_id, &redemption.reward_title)
                }
                Happened::Command => {
                    r.trigger == Trigger::Command && r.matches_command(&redemption.reward_title)
                }
                other => r.trigger.matches(other),
            }
    });
    let first = fitting.next()?;
    Some(fitting.fold(first, |best, r| {
        if r.trigger.at_least() > best.trigger.at_least() {
            r
        } else {
            best
        }
    }))
}

/// A number for the dice, different on every start of the program.
pub fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Moves the dice on and gives the next number (SplitMix64). Not for anything secret: it only
/// picks whose avatar a tomato lands on.
pub fn roll(dice: &mut u64) -> u64 {
    *dice = dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *dice;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fluxer IDs the target points at among the people on stream. `roll` is any number; it picks
/// the person for [`Target::Random`].
pub fn resolve_targets(
    target: &Target,
    input: &str,
    on_stream: &[OnStream],
    roll: u64,
) -> Vec<String> {
    let present = |id: &str| on_stream.iter().any(|p| p.fluxer_user_id == id);
    match target {
        Target::Everyone => on_stream.iter().map(|p| p.fluxer_user_id.clone()).collect(),
        Target::Speaking => on_stream
            .iter()
            .filter(|p| p.speaking)
            .map(|p| p.fluxer_user_id.clone())
            .collect(),
        Target::Quiet => on_stream
            .iter()
            .filter(|p| !p.speaking)
            .map(|p| p.fluxer_user_id.clone())
            .collect(),
        Target::Random => {
            let count = on_stream.len() as u64;
            if count == 0 {
                Vec::new()
            } else {
                vec![on_stream[(roll % count) as usize].fluxer_user_id.clone()]
            }
        }
        Target::Person { fluxer_user_id } => {
            if present(fluxer_user_id) {
                vec![fluxer_user_id.clone()]
            } else {
                Vec::new()
            }
        }
        Target::FromText { fallback } => match person_named(input, on_stream) {
            Some(id) => vec![id],
            None => fallback.iter().filter(|id| present(id)).cloned().collect(),
        },
    }
}

/// Finds who the viewer's text names: a Fluxer ID, a whole name, or the start of exactly one
/// name. Only the first word is looked at, so "Olya you are great" still finds Olya, and a
/// leading `@` is ignored.
pub fn person_named(input: &str, on_stream: &[OnStream]) -> Option<String> {
    let text = input.trim().trim_start_matches('@').trim();
    if text.is_empty() {
        return None;
    }
    if let Some(p) = on_stream.iter().find(|p| p.fluxer_user_id == text) {
        return Some(p.fluxer_user_id.clone());
    }
    if let Some(p) = on_stream.iter().find(|p| same_text(&p.display_name, text)) {
        return Some(p.fluxer_user_id.clone());
    }
    let first = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .trim_start_matches('@')
        .trim_end_matches([',', '.', '!', '?', ':'])
        .to_lowercase();
    if first.chars().count() < MIN_PREFIX_CHARS {
        return None;
    }
    if let Some(p) = on_stream
        .iter()
        .find(|p| p.display_name.to_lowercase() == first || p.fluxer_user_id == first)
    {
        return Some(p.fluxer_user_id.clone());
    }
    let mut starts = on_stream
        .iter()
        .filter(|p| p.display_name.to_lowercase().starts_with(&first));
    match (starts.next(), starts.next()) {
        (Some(only), None) => Some(only.fluxer_user_id.clone()),
        _ => None,
    }
}

/// Cuts text to `max` characters and drops control characters.
pub fn shorten(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}
