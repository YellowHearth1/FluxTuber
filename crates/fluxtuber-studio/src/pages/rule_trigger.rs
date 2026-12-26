//! The part of the rule editor that says what sets the rule off: the reward's name, or a
//! follow, a new subscription, gifted subscriptions, bits or a raid on Twitch, with "at least"
//! for the last three.

use iced::Element;
use iced::widget::column;

use crate::app::{Message, Open, RulesMsg, TriggerKind};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, picks};

fn msg(m: RulesMsg) -> Message {
    Message::Rules(m)
}

/// The words for each kind of trigger.
pub fn trigger_name(kind: TriggerKind) -> String {
    match kind {
        TriggerKind::Reward => t!("trigger-reward"),
        TriggerKind::Follow => t!("trigger-follow"),
        TriggerKind::Subscribe => t!("trigger-subscribe"),
        TriggerKind::Gift => t!("trigger-gift"),
        TriggerKind::Cheer => t!("trigger-cheer"),
        TriggerKind::Raid => t!("trigger-raid"),
        TriggerKind::Command => t!("trigger-command"),
        TriggerKind::Timer => t!("trigger-timer"),
    }
}

/// The trigger list and what goes with the chosen kind.
pub fn view<'a>(open: &Open, c: Colors) -> Element<'a, Message> {
    let rule = &open.rule;
    let kind = TriggerKind::of(rule.trigger);
    let mut part = column![widgets::choose(
        t!("rule-trigger"),
        picks(&TriggerKind::ALL, trigger_name),
        kind,
        |k| msg(RulesMsg::Trigger(k)),
    )]
    .spacing(size::S);
    part = match kind {
        TriggerKind::Reward => part
            .push(widgets::field(
                t!("rule-reward"),
                &rule.reward,
                |s| msg(RulesMsg::Reward(s)),
                None,
                false,
            ))
            .push(widgets::muted(t!("rule-reward-hint"), c)),
        TriggerKind::Command => part
            .push(widgets::field(
                t!("rule-command"),
                &rule.reward,
                |s| msg(RulesMsg::Reward(s)),
                None,
                false,
            ))
            .push(widgets::muted(t!("rule-command-hint"), c)),
        TriggerKind::Gift | TriggerKind::Cheer | TriggerKind::Raid => {
            let label = match kind {
                TriggerKind::Gift => t!("trigger-at-least-gifts"),
                TriggerKind::Cheer => t!("trigger-at-least-bits"),
                _ => t!("trigger-at-least-viewers"),
            };
            part.push(widgets::field(
                label,
                &rule.trigger.at_least().to_string(),
                |s| msg(RulesMsg::AtLeast(s)),
                None,
                false,
            ))
            .push(widgets::muted(t!("trigger-at-least-hint"), c))
        }
        TriggerKind::Timer => {
            let (every, spread) = rule.trigger.timer().unwrap_or_default();
            part.push(widgets::field(
                t!("trigger-timer-every"),
                &every.to_string(),
                |s| msg(RulesMsg::TimerEvery(s)),
                None,
                false,
            ))
            .push(widgets::field(
                t!("trigger-timer-spread"),
                &spread.to_string(),
                |s| msg(RulesMsg::TimerSpread(s)),
                None,
                false,
            ))
            .push(widgets::muted(t!("trigger-timer-hint"), c))
        }
        TriggerKind::Follow | TriggerKind::Subscribe => part,
    };
    if !matches!(kind, TriggerKind::Reward | TriggerKind::Timer) {
        part = part.push(widgets::muted(t!("trigger-twitch-hint"), c));
    }
    part.into()
}
