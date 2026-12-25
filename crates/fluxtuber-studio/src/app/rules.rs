//! Rewards page: the rule editor. One rule is open at a time; the list is saved whole, as the
//! server takes it, and the open rule can be tried on stream before it is saved.

use fluxtuber_redeems::dispatch::resolve_targets;
use fluxtuber_redeems::rules::{MAX_COOLDOWN_SECONDS, MAX_REWARD_LEN, MAX_RULES};
use fluxtuber_redeems::{EffectId, MoodAction, OnStream, Rule, SourceFilter, Target};
use iced::Task;

use super::{App, Message};
use crate::api::ApiError;

/// Longest viewer text kept in the "what the viewer types" test field.
const MAX_TEST_TEXT: usize = 200;

/// The rule being edited.
#[derive(Debug, Clone)]
pub struct Open {
    /// Its place in the list; `None` for a new rule.
    pub index: Option<usize>,
    /// The rule as edited so far.
    pub rule: Rule,
    /// Cooldown as typed, in seconds.
    pub cooldown: String,
    /// The pause for one viewer as typed, in seconds.
    pub viewer_cooldown: String,
    /// What a viewer might type, for trying a "from text" rule.
    pub test_text: String,
    /// What came of the last "try" or save, shown inside the editor where the eye is.
    pub note: Option<Note>,
}

/// A line under the editor's buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// It worked.
    Good(String),
    /// It did not.
    Bad(String),
}

/// Rule editor state.
#[derive(Debug, Default)]
pub struct Form {
    /// The open rule, if any.
    pub open: Option<Open>,
    /// A save is on its way.
    pub saving: bool,
}

/// Who a rule plays on, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// One chosen person.
    Person,
    /// The person the viewer names.
    FromText,
    /// Everyone on stream.
    Everyone,
    /// Whoever is speaking.
    Speaking,
    /// Everyone who is quiet.
    Quiet,
    /// One person picked at random.
    Random,
}

impl TargetKind {
    /// All kinds, in the order the editor lists them.
    pub const ALL: [TargetKind; 6] = [
        TargetKind::FromText,
        TargetKind::Person,
        TargetKind::Everyone,
        TargetKind::Speaking,
        TargetKind::Quiet,
        TargetKind::Random,
    ];

    /// The kind of a rule's target.
    pub fn of(target: &Target) -> Self {
        match target {
            Target::Person { .. } => TargetKind::Person,
            Target::FromText { .. } => TargetKind::FromText,
            Target::Everyone => TargetKind::Everyone,
            Target::Speaking => TargetKind::Speaking,
            Target::Quiet => TargetKind::Quiet,
            Target::Random => TargetKind::Random,
        }
    }
}

/// What a rule does to the expression or toggles, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoodKind {
    Nothing,
    Expression,
    ToggleOn,
    ToggleOff,
    /// The person's next avatar to switch to.
    NextAvatar,
}

impl MoodKind {
    pub const ALL: [MoodKind; 5] = [
        MoodKind::Nothing,
        MoodKind::Expression,
        MoodKind::ToggleOn,
        MoodKind::ToggleOff,
        MoodKind::NextAvatar,
    ];

    pub fn of(mood: Option<&MoodAction>) -> Self {
        match mood {
            None => MoodKind::Nothing,
            Some(m) if m.next_avatar => MoodKind::NextAvatar,
            Some(m) if m.toggle.is_none() => MoodKind::Expression,
            Some(m) if m.on => MoodKind::ToggleOn,
            Some(_) => MoodKind::ToggleOff,
        }
    }
}

/// The name a rule's mood change uses, empty until one is picked.
pub fn mood_name(mood: Option<&MoodAction>) -> &str {
    mood.and_then(|m| m.expression.as_deref().or(m.toggle.as_deref()))
        .unwrap_or("")
}

/// The rule's mood after another kind is picked: the seconds stay, and the name stays while
/// it is still the same kind of thing.
pub fn remood(mood: Option<&MoodAction>, kind: MoodKind) -> Option<MoodAction> {
    let seconds = mood.map_or(0, |m| m.seconds);
    let was = MoodKind::of(mood);
    let same_thing = matches!(
        (was, kind),
        (
            MoodKind::ToggleOn | MoodKind::ToggleOff,
            MoodKind::ToggleOn | MoodKind::ToggleOff
        )
    ) || was == kind;
    let name = if same_thing {
        mood_name(mood).to_owned()
    } else {
        String::new()
    };
    match kind {
        MoodKind::Nothing => None,
        MoodKind::NextAvatar => Some(MoodAction {
            next_avatar: true,
            seconds,
            ..MoodAction::default()
        }),
        MoodKind::Expression => Some(MoodAction {
            expression: Some(name),
            seconds,
            ..MoodAction::default()
        }),
        MoodKind::ToggleOn | MoodKind::ToggleOff => Some(MoodAction {
            toggle: Some(name),
            on: kind == MoodKind::ToggleOn,
            seconds,
            ..MoodAction::default()
        }),
    }
}

/// Rule editor messages.
#[derive(Debug, Clone)]
pub enum RulesMsg {
    /// Open a new rule.
    New,
    /// Open the rule at this place in the list.
    Edit(usize),
    /// Close the editor without saving (also Escape).
    Close,
    /// Switch a rule on or off straight from the list.
    Toggle(usize),
    /// Fields of the open rule.
    Trigger(TriggerKind),
    AtLeast(String),
    /// A timer's gap in seconds, as typed.
    TimerEvery(String),
    /// How much earlier or later a timer may play, as typed.
    TimerSpread(String),
    Reward(String),
    Source(SourceFilter),
    Effect(EffectId),
    /// One knob of the chosen effect, like how often it hits.
    Param(String, f64),
    /// What the rule does to the expression or toggles.
    MoodKind(MoodKind),
    /// Which expression or toggle.
    MoodName(String),
    /// How long it stays; 0 keeps it.
    MoodSeconds(u32),
    Target(TargetKind),
    /// The chosen person, or the fallback of a "from text" rule (`None`: nobody).
    Person(Option<String>),
    Cooldown(String),
    ViewerCooldown(String),
    MarkDone(bool),
    Enabled(bool),
    TestText(String),
    /// Play the open rule's effect now, saved or not.
    Try,
    /// Save the open rule.
    Save,
    /// Delete the open rule.
    Delete,
    /// The server answered a save.
    Saved(Result<Vec<Rule>, ApiError>),
    /// The server answered a try.
    Tried(Result<(), ApiError>),
}

/// A new rule as the editor first shows it.
fn blank_rule() -> Rule {
    Rule {
        id: String::new(),
        enabled: true,
        source: SourceFilter::Any,
        trigger: Default::default(),
        reward: String::new(),
        effect: EffectId::new("tomato"),
        mood: None,
        target: Target::FromText { fallback: None },
        cooldown_seconds: 0,
        viewer_cooldown_seconds: 0,
        mark_done: true,
        params: Default::default(),
    }
}

/// Every text key [`problem`] can give, for the test that each has words in both languages.
/// Why an open rule cannot be saved yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// No reward name.
    NoReward,
    /// The reward name is longer than the server keeps.
    LongReward,
    /// The pause is not a number of seconds, or too long.
    Cooldown,
    /// A timer plays too often, or its spread is as wide as its gap.
    Timer,
    /// "One person" with nobody picked.
    NoPerson,
    /// No effect and no expression or toggle: the rule would do nothing.
    NoAction,
    /// An expression or toggle change with no name picked.
    NoMoodName,
}

/// Why an open rule cannot be saved yet; `None` when it can. The editor shows it under a
/// greyed-out "Save" button.
pub fn problem(open: &Open) -> Option<Problem> {
    let reward = open.rule.reward.trim();
    if reward.is_empty() && open.rule.trigger.is_reward() {
        return Some(Problem::NoReward);
    }
    if reward.chars().count() > MAX_REWARD_LEN {
        return Some(Problem::LongReward);
    }
    for typed in [&open.cooldown, &open.viewer_cooldown] {
        match typed.trim().parse::<u32>() {
            Ok(s) if s <= MAX_COOLDOWN_SECONDS => {}
            _ if typed.trim().is_empty() => {}
            _ => return Some(Problem::Cooldown),
        }
    }
    if let Some((every, spread)) = open.rule.trigger.timer()
        && (every < fluxtuber_redeems::rules::MIN_TIMER_SECONDS || spread >= every)
    {
        return Some(Problem::Timer);
    }
    if let Target::Person { fluxer_user_id } = &open.rule.target
        && fluxer_user_id.is_empty()
    {
        return Some(Problem::NoPerson);
    }
    if open.rule.effect.is_none() && open.rule.mood.is_none() {
        return Some(Problem::NoAction);
    }
    if open.rule.mood.as_ref().is_some_and(|m| !m.next_avatar)
        && mood_name(open.rule.mood.as_ref()).is_empty()
    {
        return Some(Problem::NoMoodName);
    }
    None
}

/// The same rule aimed at another kind of target; the chosen person stays chosen.
pub fn retarget(target: &Target, kind: TargetKind) -> Target {
    let keep = match target {
        Target::Person { fluxer_user_id } if !fluxer_user_id.is_empty() => {
            Some(fluxer_user_id.clone())
        }
        Target::Person { .. }
        | Target::Everyone
        | Target::Speaking
        | Target::Quiet
        | Target::Random => None,
        Target::FromText { fallback } => fallback.clone(),
    };
    match kind {
        TargetKind::Person => Target::Person {
            fluxer_user_id: keep.unwrap_or_default(),
        },
        TargetKind::FromText => Target::FromText { fallback: keep },
        TargetKind::Everyone => Target::Everyone,
        TargetKind::Speaking => Target::Speaking,
        TargetKind::Quiet => Target::Quiet,
        TargetKind::Random => Target::Random,
    }
}

/// Seconds as the editor shows them: empty for none.
fn typed_seconds(seconds: u32) -> String {
    match seconds {
        0 => String::new(),
        s => s.to_string(),
    }
}

/// The open rule with the typed cooldowns applied.
fn finished(open: &Open) -> Rule {
    Rule {
        cooldown_seconds: open.cooldown.trim().parse().unwrap_or(0),
        viewer_cooldown_seconds: open.viewer_cooldown.trim().parse().unwrap_or(0),
        reward: open.rule.reward.trim().to_owned(),
        ..open.rule.clone()
    }
}

/// Shows a rule's expression or toggle change on one person now, to try it. It stays until
/// changed again: only a real reward puts it back after the rule's seconds. An avatar that
/// has no such name is skipped, as the server does for rewards.
async fn try_mood(
    client: &crate::api::Client,
    id: &str,
    mood: &MoodAction,
) -> Result<(), ApiError> {
    if mood.next_avatar {
        return client.clone().next_avatar(id.to_owned()).await;
    }
    let result = match (&mood.expression, &mood.toggle) {
        (Some(name), _) => {
            client
                .clone()
                .set_expression(id.to_owned(), Some(name.clone()))
                .await
        }
        (None, Some(name)) => {
            client
                .clone()
                .set_toggle(id.to_owned(), name.clone(), mood.on)
                .await
        }
        (None, None) => Ok(()),
    };
    match result {
        Err(e) if e.code == "unknown_expression" || e.code == "unknown_toggle" => Ok(()),
        other => other,
    }
}

impl App {
    pub(super) fn rules(&self) -> Vec<Rule> {
        self.data
            .as_ref()
            .map(|d| d.rewards.rules.clone())
            .unwrap_or_default()
    }

    fn on_stream(&self) -> Vec<OnStream> {
        self.data
            .as_ref()
            .map(|d| {
                d.participants
                    .iter()
                    .filter(|p| p.visible)
                    .map(|p| OnStream {
                        fluxer_user_id: p.fluxer_user_id.clone(),
                        display_name: p.display_name.clone(),
                        speaking: d.speaking.contains(&p.fluxer_user_id),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn save_rules(&mut self, rules: Vec<Rule>) -> Task<Message> {
        self.error = None;
        self.notice = None;
        self.rules.saving = true;
        let client = self.client.clone();
        Task::perform(client.set_rules(rules), |r| {
            Message::Rules(RulesMsg::Saved(r))
        })
    }

    pub(super) fn update_rules(&mut self, message: RulesMsg) -> Task<Message> {
        if let Some(task) = self.edit_field(&message) {
            return task;
        }
        match message {
            RulesMsg::New => {
                // The button is greyed out at the limit; the server checks again.
                if self.rules().len() < MAX_RULES {
                    self.rules.open = Some(Open {
                        index: None,
                        rule: blank_rule(),
                        cooldown: String::new(),
                        viewer_cooldown: String::new(),
                        test_text: String::new(),
                        note: None,
                    });
                }
                Task::none()
            }
            RulesMsg::Edit(index) => {
                if let Some(rule) = self.rules().get(index) {
                    self.rules.open = Some(Open {
                        index: Some(index),
                        cooldown: typed_seconds(rule.cooldown_seconds),
                        viewer_cooldown: typed_seconds(rule.viewer_cooldown_seconds),
                        rule: rule.clone(),
                        test_text: String::new(),
                        note: None,
                    });
                }
                Task::none()
            }
            RulesMsg::Close => {
                self.rules.open = None;
                Task::none()
            }
            RulesMsg::Toggle(index) => {
                let mut rules = self.rules();
                match rules.get_mut(index) {
                    Some(rule) => {
                        rule.enabled = !rule.enabled;
                        self.save_rules(rules)
                    }
                    None => Task::none(),
                }
            }
            RulesMsg::Try => self.try_open_rule(),
            RulesMsg::Save => {
                let Some(open) = &self.rules.open else {
                    return Task::none();
                };
                // The button is greyed out while there is a problem.
                if problem(open).is_some() {
                    return Task::none();
                }
                let rule = finished(open);
                let mut rules = self.rules();
                match open.index {
                    Some(i) if i < rules.len() => rules[i] = rule,
                    _ => rules.push(rule),
                }
                self.save_rules(rules)
            }
            RulesMsg::Delete => {
                let Some(index) = self.rules.open.as_ref().and_then(|o| o.index) else {
                    self.rules.open = None;
                    return Task::none();
                };
                let mut rules = self.rules();
                if index < rules.len() {
                    let gone = rules.remove(index);
                    self.undo = Some(super::undo::Undo::Rule(index, gone));
                }
                self.save_rules(rules)
            }
            RulesMsg::Saved(result) => {
                self.rules.saving = false;
                match result {
                    Ok(rules) => {
                        if let Some(data) = &mut self.data {
                            data.rewards.rules = rules;
                        }
                        self.rules.open = None;
                        self.notice = Some(crate::i18n::t!("notice-saved"));
                    }
                    Err(e) if self.rules.open.is_some() => {
                        self.note(Note::Bad(crate::pages::error_text(&e)));
                    }
                    Err(e) => self.error = Some(e),
                }
                self.refresh()
            }
            RulesMsg::Tried(result) => {
                self.note(match result {
                    Ok(()) => Note::Good(crate::i18n::t!("rule-try-sent")),
                    Err(e) => Note::Bad(crate::pages::error_text(&e)),
                });
                Task::none()
            }
            // Field edits were handled above.
            _ => Task::none(),
        }
    }

    /// Changes a field of the open rule. `None` when the message is not a field edit.
    fn edit_field(&mut self, message: &RulesMsg) -> Option<Task<Message>> {
        let open = self.rules.open.as_mut()?;
        let rule = &mut open.rule;
        let before = (
            rule.clone(),
            open.cooldown.clone(),
            open.viewer_cooldown.clone(),
        );
        match message {
            RulesMsg::Trigger(kind) => trigger::retrigger(rule, *kind),
            RulesMsg::AtLeast(typed) => trigger::set_at_least(rule, typed),
            RulesMsg::TimerEvery(typed) => trigger::set_timer(rule, typed, false),
            RulesMsg::TimerSpread(typed) => trigger::set_timer(rule, typed, true),
            RulesMsg::Reward(v) => rule.reward = v.chars().take(MAX_REWARD_LEN).collect(),
            RulesMsg::Source(v) => rule.source = *v,
            RulesMsg::Effect(v) => {
                // Another effect has other knobs.
                if rule.effect != *v {
                    rule.params.clear();
                }
                rule.effect = v.clone();
            }
            RulesMsg::Param(key, value) => {
                let number = if value.fract() == 0.0 && value.abs() < 1e15 {
                    serde_json::Number::from(*value as i64)
                } else {
                    serde_json::Number::from_f64(*value).unwrap_or_else(|| 0.into())
                };
                rule.params.insert(key.clone(), number);
            }
            RulesMsg::MoodKind(kind) => rule.mood = remood(rule.mood.as_ref(), *kind),
            RulesMsg::MoodName(name) => {
                if let Some(m) = &mut rule.mood {
                    match (&mut m.expression, &mut m.toggle) {
                        (Some(n), _) | (None, Some(n)) => n.clone_from(name),
                        (None, None) => {}
                    }
                }
            }
            RulesMsg::MoodSeconds(s) => {
                if let Some(m) = &mut rule.mood {
                    m.seconds = *s;
                }
            }
            RulesMsg::Target(kind) => rule.target = retarget(&rule.target, *kind),
            RulesMsg::Person(id) => match &mut rule.target {
                Target::Person { fluxer_user_id } => {
                    *fluxer_user_id = id.clone().unwrap_or_default();
                }
                Target::FromText { fallback } => *fallback = id.clone(),
                Target::Everyone | Target::Speaking | Target::Quiet | Target::Random => {}
            },
            RulesMsg::Cooldown(v) => {
                open.cooldown = v.chars().filter(char::is_ascii_digit).take(4).collect();
            }
            RulesMsg::ViewerCooldown(v) => {
                open.viewer_cooldown = v.chars().filter(char::is_ascii_digit).take(4).collect();
            }
            RulesMsg::MarkDone(v) => rule.mark_done = *v,
            RulesMsg::Enabled(v) => rule.enabled = *v,
            RulesMsg::TestText(v) => open.test_text = v.chars().take(MAX_TEST_TEXT).collect(),
            _ => return None,
        }
        let after = (
            open.rule.clone(),
            open.cooldown.clone(),
            open.viewer_cooldown.clone(),
        );
        if before != after {
            open.note = None;
        }
        Some(Task::none())
    }

    /// Plays the open rule's effect on the people it would reach now, without saving it.
    fn try_open_rule(&mut self) -> Task<Message> {
        let Some(open) = &self.rules.open else {
            return Task::none();
        };
        let roll = fluxtuber_redeems::dispatch::clock_seed();
        let targets = resolve_targets(&open.rule.target, &open.test_text, &self.on_stream(), roll);
        if targets.is_empty() {
            self.note(Note::Bad(crate::i18n::t!("rule-try-nobody")));
            return Task::none();
        }
        let effect = open.rule.effect.clone();
        let params = open.rule.params.clone();
        let mood = open.rule.mood.clone();
        let client = self.client.clone();
        let play = async move {
            for id in targets {
                if let Some(m) = &mood {
                    try_mood(&client, &id, m).await?;
                }
                if !effect.is_none() {
                    client
                        .clone()
                        .play(effect.clone(), Some(id), params.clone())
                        .await?;
                }
            }
            Ok(())
        };
        Task::perform(play, |r| Message::Rules(RulesMsg::Tried(r)))
    }

    fn note(&mut self, note: Note) {
        if let Some(open) = &mut self.rules.open {
            open.note = Some(note);
        }
    }
}

#[cfg(test)]
mod tests;
mod trigger;
pub use trigger::TriggerKind;
