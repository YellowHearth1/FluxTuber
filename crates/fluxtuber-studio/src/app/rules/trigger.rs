//! What sets a rule off, as the rule editor offers it: a reward, or a follow, a new
//! subscription, gifted subscriptions, bits or a raid on Twitch.

use fluxtuber_redeems::rules::MAX_AT_LEAST;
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
}

impl TriggerKind {
    /// All kinds, in the order the editor lists them.
    pub const ALL: [TriggerKind; 6] = [
        TriggerKind::Reward,
        TriggerKind::Follow,
        TriggerKind::Subscribe,
        TriggerKind::Gift,
        TriggerKind::Cheer,
        TriggerKind::Raid,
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
        }
    }
}

/// The rule set off by another kind of trigger. The "at least" stays when the new kind has
/// one too; anything but a reward comes from Twitch only, so the rule listens to Twitch.
pub fn retrigger(rule: &mut Rule, kind: TriggerKind) {
    let at_least = rule.trigger.at_least().max(1);
    rule.trigger = match kind {
        TriggerKind::Reward => Trigger::Reward,
        TriggerKind::Follow => Trigger::Follow,
        TriggerKind::Subscribe => Trigger::Subscribe,
        TriggerKind::Gift => Trigger::Gift { at_least },
        TriggerKind::Cheer => Trigger::Cheer { at_least },
        TriggerKind::Raid => Trigger::Raid { at_least },
    };
    if kind != TriggerKind::Reward {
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
}
