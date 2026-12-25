//! The open reward rule: what the viewer redeems, what plays, on whom, and how often.
//! Every choice is a list, so a rule can only be saved in a shape the server accepts.

use fluxtuber_format::effect::{self, Param, ParamKind};
use fluxtuber_redeems::{EffectId, SourceFilter, Target};
use iced::widget::{checkbox, column, pick_list, slider, text};
use iced::{Element, Length};

use super::rewards::person_label;
use crate::api::EffectSummary;
use crate::app::{App, Message, Note, Open, Problem, RulesMsg, TargetKind, problem};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Pick, Tone, picks};

fn msg(m: RulesMsg) -> Message {
    Message::Rules(m)
}

/// The name an effect file gives itself, in the window's language: from the server's list,
/// else from the built-ins. An effect nobody knows shows its id.
pub fn effect_name(effect: &EffectId, known: &[EffectSummary]) -> String {
    if effect.is_none() {
        return t!("rule-no-effect");
    }
    let lang = crate::i18n::current();
    known
        .iter()
        .find(|e| e.id == effect.as_str())
        .map(|e| e.name.get(lang).to_owned())
        .or_else(|| effect::builtin(effect.as_str()).map(|e| e.name.get(lang).to_owned()))
        .unwrap_or_else(|| effect.to_string())
}

/// The effects a rule can play, in the server's order. Before the server has answered, the
/// built-ins.
fn effect_picks(known: &[EffectSummary]) -> Vec<Pick<EffectId>> {
    let lang = crate::i18n::current();
    // "No effect" comes first, for rules that only change an expression or a toggle.
    let none = Pick {
        value: EffectId::default(),
        label: t!("rule-no-effect"),
    };
    let effects: Vec<Pick<EffectId>> = if known.is_empty() {
        effect::builtins()
            .iter()
            .map(|e| Pick {
                value: EffectId::new(e.id.clone()),
                label: e.name.get(lang).to_owned(),
            })
            .collect()
    } else {
        known
            .iter()
            .map(|e| Pick {
                value: EffectId::new(e.id.clone()),
                label: e.name.get(lang).to_owned(),
            })
            .collect()
    };
    std::iter::once(none).chain(effects).collect()
}

/// The knobs of an effect, from the server's list, else from the built-ins.
fn params_of(effect: &EffectId, known: &[EffectSummary]) -> Vec<Param> {
    known
        .iter()
        .find(|e| e.id == effect.as_str())
        .map(|e| e.params.clone())
        .or_else(|| effect::builtin(effect.as_str()).map(|e| e.params.clone()))
        .unwrap_or_default()
}

/// One slider per knob of the chosen effect, set to the rule's value or the effect's own.
fn param_sliders<'a>(open: &Open, app: &'a App) -> Option<Element<'a, Message>> {
    let lang = crate::i18n::current();
    let params = params_of(&open.rule.effect, known_effects(app));
    if params.is_empty() {
        return None;
    }
    let mut part = column![].spacing(size::S);
    for p in params {
        let (lo, hi) = p.range();
        let value = open
            .rule
            .params
            .get(&p.key)
            .and_then(serde_json::Number::as_f64)
            .map_or(p.default, |v| v.clamp(lo, hi));
        let (step, shown) = match p.kind {
            ParamKind::Percent => (1.0, format!("{value:.0} %")),
            ParamKind::Integer => (1.0, format!("{value:.0}")),
            ParamKind::Seconds => (0.5, t!("rule-param-seconds", value = format!("{value:.1}"))),
            ParamKind::Number => (((hi - lo) / 100.0).max(0.01), format!("{value:.2}")),
        };
        let label = p
            .label
            .as_ref()
            .map_or_else(|| p.key.clone(), |l| l.get(lang).to_owned());
        let key = p.key.clone();
        part = part.push(
            column![
                text(format!("{label}: {shown}")).size(size::TEXT_S),
                slider(lo..=hi, value, move |v| msg(RulesMsg::Param(
                    key.clone(),
                    v
                )))
                .step(step),
            ]
            .spacing(size::XS),
        );
    }
    Some(part.into())
}

/// The server's list of effects, empty until it has answered.
pub fn known_effects(app: &App) -> &[EffectSummary] {
    app.data
        .as_ref()
        .map_or(&[], |d| d.rewards.effects.as_slice())
}

/// The words for where redemptions come from.
pub fn source_name(source: SourceFilter) -> String {
    match source {
        SourceFilter::Any => t!("source-any"),
        SourceFilter::Twitch => "Twitch".to_owned(),
        SourceFilter::Syrnykcast => "SyrnykCast".to_owned(),
    }
}

fn target_name(kind: TargetKind) -> String {
    match kind {
        TargetKind::FromText => t!("target-from-text"),
        TargetKind::Person => t!("target-person"),
        TargetKind::Everyone => t!("target-everyone"),
        TargetKind::Speaking => t!("target-speaking"),
        TargetKind::Quiet => t!("target-quiet"),
        TargetKind::Random => t!("target-random"),
    }
}

fn problem_text(problem: Problem) -> String {
    match problem {
        Problem::NoReward => t!("rule-problem-reward"),
        Problem::LongReward => t!(
            "rule-problem-reward-long",
            max = fluxtuber_redeems::rules::MAX_REWARD_LEN
        ),
        Problem::Cooldown => t!(
            "rule-problem-cooldown",
            max = fluxtuber_redeems::rules::MAX_COOLDOWN_SECONDS
        ),
        Problem::Timer => t!(
            "rule-problem-timer",
            min = fluxtuber_redeems::rules::MIN_TIMER_SECONDS
        ),
        Problem::NoPerson => t!("rule-problem-person"),
        Problem::NoAction => t!("rule-problem-action"),
        Problem::NoMoodName => t!("rule-problem-mood-name"),
    }
}

/// A labelled list whose choice becomes a rule message.
fn choose<'a, T>(
    label: String,
    options: Vec<Pick<T>>,
    selected: T,
    on_pick: fn(T) -> RulesMsg,
) -> Element<'a, Message>
where
    T: Clone + PartialEq + 'a,
{
    widgets::choose(label, options, selected, move |v| msg(on_pick(v)))
}

/// Who the rule plays on, and the person list that goes with it.
fn who<'a>(open: &Open, app: &'a App) -> Element<'a, Message> {
    let kind = TargetKind::of(&open.rule.target);
    let mut part = column![choose(
        t!("rule-target"),
        picks(&TargetKind::ALL, target_name),
        kind,
        RulesMsg::Target
    )]
    .spacing(size::M);
    let people = app.data.as_ref().map_or(&[][..], |d| &d.participants[..]);
    let mut options: Vec<Pick<Option<String>>> = people
        .iter()
        .map(|p| Pick {
            value: Some(p.fluxer_user_id.clone()),
            label: widgets::short(&p.display_name, widgets::NAME_CHARS),
        })
        .collect();
    let (label, current) = match &open.rule.target {
        Target::Everyone | Target::Speaking | Target::Quiet | Target::Random => {
            return part.into();
        }
        Target::Person { fluxer_user_id } => (
            t!("rule-person"),
            Some(fluxer_user_id.clone()).filter(|id| !id.is_empty()),
        ),
        Target::FromText { fallback } => {
            options.insert(
                0,
                Pick {
                    value: None,
                    label: t!("rule-nobody"),
                },
            );
            (t!("rule-fallback"), fallback.clone())
        }
    };
    // Someone saved earlier who has since left the list still shows, by ID.
    if let Some(id) = &current
        && !options.iter().any(|p| p.value.as_ref() == Some(id))
    {
        options.push(Pick {
            value: Some(id.clone()),
            label: widgets::short(&person_label(id, people), widgets::NAME_CHARS),
        });
    }
    let chosen = options.iter().find(|p| p.value == current).cloned();
    part = part.push(
        column![
            text(label).size(size::TEXT_S),
            pick_list(options, chosen, |p: Pick<Option<String>>| {
                msg(RulesMsg::Person(p.value))
            })
            .placeholder(t!("rule-pick-person"))
            .padding(size::S)
            .width(Length::Fill),
        ]
        .spacing(size::XS),
    );
    part.into()
}

/// The editor card for the open rule.
pub fn view<'a>(open: &Open, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let rule = &open.rule;
    let busy = app.rules.saving;
    let trouble = problem(open);
    let mut form = column![
        widgets::heading(if open.index.is_some() {
            t!("rule-edit-title")
        } else {
            t!("rule-new-title")
        }),
        super::rule_trigger::view(open, c),
    ]
    // Follows, subscriptions, bits and raids come only from Twitch: no platform to pick.
    .push(rule.trigger.is_reward().then(|| {
        choose(
            t!("rule-source"),
            picks(
                &[
                    SourceFilter::Any,
                    SourceFilter::Twitch,
                    SourceFilter::Syrnykcast,
                ],
                source_name,
            ),
            rule.source,
            RulesMsg::Source,
        )
    }))
    .push(choose(
        t!("rule-effect"),
        effect_picks(known_effects(app)),
        rule.effect.clone(),
        RulesMsg::Effect,
    ))
    .push(param_sliders(open, app))
    .push(super::rule_mood::view(open, app))
    .push(who(open, app))
    .push(widgets::field(
        t!("rule-cooldown"),
        &open.cooldown,
        |s| msg(RulesMsg::Cooldown(s)),
        None,
        false,
    ))
    // A timer has no viewers to keep apart.
    .push(rule.trigger.timer().is_none().then(|| {
        widgets::field(
            t!("rule-viewer-cooldown"),
            &open.viewer_cooldown,
            |s| msg(RulesMsg::ViewerCooldown(s)),
            None,
            false,
        )
    }))
    .spacing(size::M);
    if rule.source != SourceFilter::Twitch && rule.trigger.is_reward() {
        form = form.push(
            checkbox(rule.mark_done)
                .label(t!("rule-mark-done"))
                .on_toggle(|on| msg(RulesMsg::MarkDone(on))),
        );
    }
    form = form.push(
        checkbox(rule.enabled)
            .label(t!("rule-enabled"))
            .on_toggle(|on| msg(RulesMsg::Enabled(on))),
    );
    if matches!(rule.target, Target::FromText { .. }) {
        form = form.push(widgets::field(
            t!("rule-test-text"),
            &open.test_text,
            |s| msg(RulesMsg::TestText(s)),
            Some(msg(RulesMsg::Try)),
            false,
        ));
    }
    if let Some(trouble) = trouble {
        form = form.push(widgets::status(problem_text(trouble), Tone::Wait, c));
    }
    let save = (trouble.is_none() && !busy).then_some(msg(RulesMsg::Save));
    form = form.push(widgets::actions(vec![
        widgets::primary(t!("rule-save"), save, c),
        widgets::secondary(t!("rule-try"), (!busy).then_some(msg(RulesMsg::Try)), c),
        widgets::secondary(t!("rule-cancel"), Some(msg(RulesMsg::Close)), c),
    ]));
    if open.index.is_some() {
        let delete = (!busy).then_some(msg(RulesMsg::Delete));
        form = form.push(widgets::danger(t!("rule-delete"), delete, c));
    }
    match &open.note {
        Some(Note::Good(line)) => form = form.push(widgets::status(line.clone(), Tone::Good, c)),
        Some(Note::Bad(line)) => form = form.push(widgets::status(line.clone(), Tone::Bad, c)),
        None => {}
    }
    form = form.push(widgets::muted(t!("rule-escape"), c));
    widgets::card(form, c)
}
