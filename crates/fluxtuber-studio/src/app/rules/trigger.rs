//! What sets a rule off, as the rule editor offers it: a reward, a follow, a new
//! subscription, gifted subscriptions, bits or a raid on Twitch, or a timer.

use fluxtuber_redeems::rules::{MAX_AT_LEAST, MAX_TIMER_SECONDS};
use fluxtuber_redeems::{Rule, SourceFilter, Trigger};

/// The kinds of trigger, without their numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Reward,
    Follow,
    Subscribe,
    Gift,
    Cheer,
    Raid,
    Command,
    Timer,
}

impl TriggerKind {
    /// All kinds, in the order the editor lists them.
    pub const ALL: [TriggerKind; 8] = [
        TriggerKind::Reward,
        TriggerKind::Follow,
        TriggerKind::Subscribe,
        TriggerKind::Gift,
        TriggerKind::Cheer,
        TriggerKind::Raid,
        TriggerKind::Command,
        TriggerKind::Timer,
    ];

    /// The kind of a rule's trigger.
    pub fn of(trigger: Trigger) -> Self {
        match trigger {
            Trigger::Reward => TriggerKind::Reward,
            Trigger::Follow => TriggerKind::Follow,
            Trigger::Subscribe => TriggerKind::Subscribe,
            Trigger::Gift { .. } => TriggerKind::Gift,
            Trigger::Cheer { .. } => TriggerKind::Cheer,
            Trigger::Raid { .. } => TriggerKind::Raid,
            Trigger::Command => TriggerKind::Command,
            Trigger::Timer { .. } => TriggerKind::Timer,
        }
    }
}

/// The rule set off by another kind of trigger. The "at least" stays when the new kind has
/// one too; follows, subscriptions, gifts, bits and raids come from Twitch only, so the rule
/// listens to Twitch. A timer starts at once a minute.
pub fn retrigger(rule: &mut Rule, kind: TriggerKind) {
    let at_least = rule.trigger.at_least().max(1);
    rule.trigger = match kind {
        TriggerKind::Reward => Trigger::Reward,
        TriggerKind::Follow => Trigger::Follow,
        TriggerKind::Subscribe => Trigger::Subscribe,
        TriggerKind::Gift => Trigger::Gift { at_least },
        TriggerKind::Cheer => Trigger::Cheer { at_least },
        TriggerKind::Raid => Trigger::Raid { at_least },
        TriggerKind::Command => Trigger::Command,
        TriggerKind::Timer => Trigger::Timer {
            every_seconds: 60,
            spread_seconds: 0,
        },
    };
    if !matches!(kind, TriggerKind::Reward | TriggerKind::Timer) {
        rule.source = SourceFilter::Twitch;
    }
}

/// Sets the "at least" from what was typed: digits only, 1 at the least.
pub fn set_at_least(rule: &mut Rule, typed: &str) {
    let digits: String = typed.chars().filter(char::is_ascii_digit).take(7).collect();
    let n = digits.parse::<u32>().unwrap_or(1).clamp(1, MAX_AT_LEAST);
    match &mut rule.trigger {
        Trigger::Gift { at_least } | Trigger::Cheer { at_least } | Trigger::Raid { at_least } => {
            *at_least = n;
        }
        _ => {}
    }
}

/// Sets a timer's gap (`spread` false) or spread from what was typed: digits only, at most a
/// day. Too short a gap is left for the editor to point out, so typing "30" can pass "3".
pub fn set_timer(rule: &mut Rule, typed: &str, spread: bool) {
    let digits: String = typed.chars().filter(char::is_ascii_digit).take(6).collect();
    let n = digits.parse::<u32>().unwrap_or(0).min(MAX_TIMER_SECONDS);
    if let Trigger::Timer {
        every_seconds,
        spread_seconds,
    } = &mut rule.trigger
    {
        *(if spread {
            spread_seconds
        } else {
            every_seconds
        }) = n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_stays_across_kinds_and_other_triggers_listen_to_twitch() {
        let mut rule: Rule =
            serde_json::from_str(r#"{"reward":"Pet","effect":"pet","target":{"kind":"everyone"}}"#)
                .expect("a rule");
        retrigger(&mut rule, TriggerKind::Cheer);
        assert_eq!(rule.trigger, Trigger::Cheer { at_least: 1 });
        assert_eq!(rule.source, SourceFilter::Twitch);
        set_at_least(&mut rule, "5o0");
        assert_eq!(rule.trigger, Trigger::Cheer { at_least: 50 });
        retrigger(&mut rule, TriggerKind::Raid);
        assert_eq!(rule.trigger, Trigger::Raid { at_least: 50 });
        set_at_least(&mut rule, "");
        assert_eq!(rule.trigger.at_least(), 1);
        set_at_least(&mut rule, "99999999");
        assert_eq!(rule.trigger.at_least(), 9_999_999.min(MAX_AT_LEAST));
        retrigger(&mut rule, TriggerKind::Reward);
        assert_eq!(TriggerKind::of(rule.trigger), TriggerKind::Reward);
    }

    #[test]
    fn a_timer_keeps_what_was_typed_up_to_a_day() {
        let mut rule: Rule =
            serde_json::from_str(r#"{"reward":"Pet","effect":"pet","target":{"kind":"everyone"}}"#)
                .expect("a rule");
        retrigger(&mut rule, TriggerKind::Timer);
        assert_eq!(rule.source, SourceFilter::Any, "a timer is no Twitch event");
        set_timer(&mut rule, "3", false);
        set_timer(&mut rule, "1o", true);
        assert_eq!(rule.trigger.timer(), Some((3, 1)));
        set_timer(&mut rule, "9999999", false);
        assert_eq!(rule.trigger.timer(), Some((MAX_TIMER_SECONDS, 1)));
    }
}
