//! "Recent rewards" on the Rewards page: what viewers redeemed and what it did.
//! The server keeps the last 20; the page reads them again every few seconds while open.

use std::time::{SystemTime, UNIX_EPOCH};

use fluxtuber_redeems::Source;
use iced::Element;
use iced::widget::column;

use super::rewards::person_label;
use super::rule_editor::{effect_name, known_effects};
use crate::api::{EffectSummary, Participant, RewardLog, RewardOutcome};
use crate::app::{App, Message};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets;

/// Milliseconds since 1970 by this computer's clock.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// "just now", "12 s ago", "3 min ago" or "2 h ago". Relative times need no time zone.
pub fn ago(at_ms: i64, now_ms: i64) -> String {
    let seconds: i64 = (now_ms - at_ms).max(0) / 1000;
    let minutes: i64 = seconds / 60;
    let hours: i64 = seconds / 3600;
    match seconds {
        0..5 => t!("recent-now"),
        5..60 => t!("recent-seconds", n = seconds),
        60..3600 => t!("recent-minutes", n = minutes),
        _ => t!("recent-hours", n = hours),
    }
}

fn platform(source: Source) -> &'static str {
    match source {
        Source::Twitch => "Twitch",
        Source::Syrnykcast => "SyrnykCast",
        Source::Timer => "FluxTuber",
    }
}

fn skipped(reason: &str) -> String {
    match reason {
        "duplicate" => t!("skip-duplicate"),
        "no_rule" => t!("skip-no-rule"),
        "cooldown" => t!("skip-cooldown"),
        "viewer_cooldown" => t!("skip-viewer-cooldown"),
        "too_many" => t!("skip-too-many"),
        "no_target" => t!("skip-no-target"),
        _ => t!("skip-other"),
    }
}

/// What the redemption did, with names from the roster.
fn outcome(entry: &RewardLog, people: &[Participant], effects: &[EffectSummary]) -> String {
    match &entry.outcome {
        RewardOutcome::Fired { effect, targets } => {
            let names: Vec<String> = targets
                .iter()
                .map(|id| widgets::short(&person_label(id, people), widgets::NAME_CHARS))
                .collect();
            format!("{} → {}", effect_name(effect, effects), names.join(", "))
        }
        RewardOutcome::Skipped { reason } => skipped(reason),
    }
}

/// One line: when, where, which reward, who, and what happened.
pub fn line(
    entry: &RewardLog,
    people: &[Participant],
    effects: &[EffectSummary],
    now_ms: i64,
) -> String {
    let head = format!(
        "{} · {} · {}",
        ago(entry.at, now_ms),
        platform(entry.source),
        widgets::short(&what(entry), widgets::NAME_CHARS),
    );
    let outcome = outcome(entry, people, effects);
    // A timer has no viewer.
    match entry.viewer.trim() {
        "" => format!("{head}: {outcome}"),
        viewer => format!(
            "{head} · {}: {outcome}",
            widgets::short(viewer, widgets::NAME_CHARS)
        ),
    }
}

/// The reward's name, or the follow, subscription, gift, cheer or raid with its number.
fn what(entry: &RewardLog) -> String {
    use crate::app::TriggerKind;
    let kind = match entry.trigger.as_deref() {
        Some("follow") => TriggerKind::Follow,
        Some("subscribe") => TriggerKind::Subscribe,
        Some("gift") => TriggerKind::Gift,
        Some("cheer") => TriggerKind::Cheer,
        Some("raid") => TriggerKind::Raid,
        Some("command") => return format!("!{}", entry.reward.trim()),
        Some("timer") => TriggerKind::Timer,
        _ => return entry.reward.trim().to_owned(),
    };
    let name = super::rule_trigger::trigger_name(kind);
    match entry.amount {
        Some(n) => format!("{name} ({n})"),
        None => name,
    }
}

pub fn view<'a>(log: &[RewardLog], people: &[Participant], app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut list = column![widgets::heading(t!("rewards-recent"))].spacing(size::S);
    if log.is_empty() {
        list = list.push(widgets::muted(t!("rewards-recent-empty"), c));
    }
    let now = now_ms();
    for entry in log {
        list = list.push(widgets::body(line(entry, people, known_effects(app), now)));
    }
    widgets::card(list, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_relative() {
        assert_eq!(ago(10_000, 12_000), t!("recent-now"));
        assert_eq!(ago(0, 30_000), t!("recent-seconds", n = 30));
        assert_eq!(ago(0, 125_000), t!("recent-minutes", n = 2));
        assert_eq!(ago(0, 7_300_000), t!("recent-hours", n = 2));
        // A clock that runs behind the server's never shows a negative time.
        assert_eq!(ago(50_000, 0), t!("recent-now"));
    }

    #[test]
    fn lines_name_people_from_the_roster() {
        let people = vec![Participant {
            fluxer_user_id: "100".into(),
            display_name: "Оля".into(),
            avatar: "a".into(),
            visible: true,
            wardrobe: Vec::new(),
            voice: Default::default(),
            voice_delay_ms: 0,
        }];
        let fired = RewardLog {
            at: 0,
            source: Source::Twitch,
            reward: "Tomato".into(),
            trigger: None,
            amount: None,
            viewer: "Ann".into(),
            outcome: RewardOutcome::Fired {
                effect: "tomato".into(),
                targets: vec!["100".into(), "200".into()],
            },
        };
        let text = line(&fired, &people, &[], 0);
        assert!(text.contains("Twitch · Tomato · Ann"), "{text}");
        assert!(text.ends_with("→ Оля, 200"), "{text}");
        let skipped = RewardLog {
            outcome: RewardOutcome::Skipped {
                reason: "cooldown".into(),
            },
            ..fired
        };
        assert!(line(&skipped, &people, &[], 0).ends_with(&t!("skip-cooldown")));
        let cheer = RewardLog {
            reward: String::new(),
            trigger: Some("cheer".into()),
            amount: Some(300),
            ..skipped
        };
        let words = format!("{} (300)", t!("trigger-cheer"));
        assert!(line(&cheer, &people, &[], 0).contains(&words));
    }
}
