//! Rewards page: connecting Twitch and SyrnykCast, the reward rules, and the stop button.
//! The open rule is edited in `rule_editor`; Escape closes it. Recent rewards come last.

use fluxtuber_redeems::rules::MAX_RULES;
use fluxtuber_redeems::{Rule, Target};
use iced::widget::{checkbox, column, container, row};
use iced::{Alignment, Element, Length};

use super::rule_editor::{self, effect_name, source_name};
use crate::api::{EffectSummary, Participant};
use crate::app::{App, Message, RulesMsg};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Tone};

fn msg(m: RulesMsg) -> Message {
    Message::Rules(m)
}

/// The name shown for a Fluxer ID: the person's name if they are on the list.
pub fn person_label(id: &str, people: &[Participant]) -> String {
    people
        .iter()
        .find(|p| p.fluxer_user_id == id)
        .map_or_else(|| id.to_owned(), |p| p.display_name.clone())
}

/// "Tomato · Twitch · whoever the viewer names", in one line.
/// The rule's title in the list: the reward's name, or the trigger with its number.
fn rule_title(rule: &Rule) -> String {
    let kind = crate::app::TriggerKind::of(rule.trigger);
    if let Some((every, _)) = rule.trigger.timer() {
        return t!("trigger-title-timer", seconds = every);
    }
    match rule.trigger.at_least() {
        _ if rule.trigger.is_reward() => rule.reward.trim().to_owned(),
        _ if rule.trigger == fluxtuber_redeems::Trigger::Command => {
            fluxtuber_redeems::rules::command_word(&rule.reward)
                .map_or_else(|| rule.reward.trim().to_owned(), |w| format!("!{w}"))
        }
        0 => super::rule_trigger::trigger_name(kind),
        n => t!(
            "trigger-title-at-least",
            what = super::rule_trigger::trigger_name(kind),
            count = n
        ),
    }
}

fn summary(rule: &Rule, people: &[Participant], effects: &[EffectSummary]) -> String {
    let who = match &rule.target {
        Target::Everyone => t!("target-everyone"),
        Target::FromText { .. } => t!("target-from-text"),
        Target::Speaking => t!("target-speaking"),
        Target::Quiet => t!("target-quiet"),
        Target::Random => t!("target-random"),
        Target::Person { fluxer_user_id } => {
            widgets::short(&person_label(fluxer_user_id, people), widgets::NAME_CHARS)
        }
    };
    let mood = rule.mood.as_ref().map(|m| {
        let name = crate::app::mood_name(Some(m)).to_owned();
        match crate::app::MoodKind::of(Some(m)) {
            crate::app::MoodKind::ToggleOff => t!("rule-mood-summary-off", name = name),
            crate::app::MoodKind::ToggleOn => t!("rule-mood-summary-on", name = name),
            crate::app::MoodKind::NextAvatar => t!("rule-mood-summary-next-avatar"),
            crate::app::MoodKind::TakeOff => t!("rule-mood-summary-take-off"),
            _ => t!("rule-mood-summary", name = name),
        }
    });
    let what = match mood {
        None => effect_name(&rule.effect, effects),
        Some(m) if rule.effect.is_none() => m,
        Some(m) => format!("{} + {m}", effect_name(&rule.effect, effects)),
    };
    if rule.trigger.timer().is_some() {
        // A timer comes from no platform.
        return format!("{what} · {who}");
    }
    format!("{} · {} · {}", what, source_name(rule.source), who)
}

fn rule_line<'a>(
    index: usize,
    rule: &Rule,
    people: &[Participant],
    app: &'a App,
) -> Element<'a, Message> {
    let c = app.colors();
    let busy = app.rules.saving || app.rules.open.is_some();
    widgets::card(
        row![
            checkbox(rule.enabled)
                .on_toggle_maybe((!busy).then_some(move |_| msg(RulesMsg::Toggle(index)))),
            container(
                column![
                    widgets::body(widgets::short(&rule_title(rule), widgets::NAME_CHARS)),
                    widgets::muted(summary(rule, people, rule_editor::known_effects(app)), c),
                ]
                .spacing(size::XS)
            )
            .width(Length::Fill),
            widgets::secondary(
                t!("rule-edit"),
                (!busy).then_some(msg(RulesMsg::Edit(index))),
                c
            ),
        ]
        .spacing(size::M)
        .align_y(Alignment::Center),
        c,
    )
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    let r = &data.rewards;
    let people = &data.participants;
    let mut page = column![
        widgets::title(t!("rewards-title")),
        widgets::muted(t!("rewards-intro"), c),
        super::links::view(app),
        widgets::heading(t!("rewards-rules", count = r.rules.len())),
        widgets::muted(t!("rules-hint"), c),
    ]
    .spacing(size::M);

    let editing = app.rules.open.as_ref();
    if r.rules.is_empty() && editing.is_none() {
        page = page.push(widgets::muted(t!("rules-empty"), c));
    }
    for (index, rule) in r.rules.iter().enumerate() {
        match editing {
            // The open rule is shown as the editor in its own place in the list.
            Some(open) if open.index == Some(index) => {
                page = page.push(rule_editor::view(open, app));
            }
            _ => page = page.push(rule_line(index, rule, people, app)),
        }
    }
    match editing {
        Some(open) if open.index.is_none() => page = page.push(rule_editor::view(open, app)),
        Some(_) => {}
        None if r.rules.len() >= MAX_RULES => {
            page = page.push(widgets::muted(t!("rules-full", max = MAX_RULES), c));
        }
        None => {
            let add = (!app.rules.saving).then_some(msg(RulesMsg::New));
            let mut buttons = vec![widgets::primary(t!("rule-add"), add, c)];
            if r.rules.is_empty() {
                let examples = (!app.rules.saving).then_some(msg(RulesMsg::Examples));
                buttons.push(widgets::secondary(t!("rules-examples"), examples, c));
            }
            page = page.push(widgets::actions(buttons));
        }
    }
    page.push(widgets::danger(
        t!("rewards-stop"),
        Some(Message::StopEffects),
        c,
    ))
    .push(super::reward_log::view(&r.log, people, app))
    .into()
}
