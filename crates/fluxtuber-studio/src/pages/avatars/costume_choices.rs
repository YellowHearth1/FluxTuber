//! Per person on the Avatars page: for each effect that puts a costume on, what this person
//! wears instead (docs/effects/SPEC.md §6.4): the effect's own costume, none, or one of the
//! costumes of their avatar.

use std::fmt;

use iced::widget::{column, pick_list, row, text};
use iced::{Element, Length};

use crate::api::{CostumeChoice, EffectSummary, Participant, Rewards};
use crate::app::{Message, RosterMsg};
use crate::i18n::{self, t};
use crate::theme::{Colors, size};
use crate::widgets;

/// One answer in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wear {
    /// What the effect itself puts on.
    Effect,
    /// No costume.
    Nothing,
    /// One of the avatar's costumes, by name.
    Own(String),
}

impl Wear {
    fn of(choice: Option<&CostumeChoice>) -> Self {
        match choice {
            Some(c) if c.skip => Self::Nothing,
            Some(CostumeChoice {
                costume: Some(name),
                ..
            }) => Self::Own(name.clone()),
            _ => Self::Effect,
        }
    }

    fn choice(&self) -> Option<CostumeChoice> {
        match self {
            Self::Effect => None,
            Self::Nothing => Some(CostumeChoice {
                costume: None,
                skip: true,
            }),
            Self::Own(name) => Some(CostumeChoice {
                costume: Some(name.clone()),
                skip: false,
            }),
        }
    }
}

impl fmt::Display for Wear {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Effect => f.write_str(&t!("costume-choice-effect")),
            Self::Nothing => f.write_str(&t!("costume-choice-none")),
            Self::Own(name) => f.write_str(&widgets::short(name, widgets::NAME_CHARS)),
        }
    }
}

/// The effects that put a costume on.
fn costume_effects(rewards: &Rewards) -> Vec<&EffectSummary> {
    rewards.effects.iter().filter(|e| e.costume).collect()
}

/// Whether the person already has a choice of their own for some effect.
pub(super) fn has_choices(rewards: &Rewards, person: &str) -> bool {
    rewards
        .costume_overrides
        .values()
        .any(|people| people.contains_key(person))
}

/// One row per costume effect, or nothing when no effect puts a costume on.
pub(super) fn view<'a>(
    p: &Participant,
    costumes: &[String],
    rewards: &Rewards,
    c: Colors,
) -> Option<Element<'a, Message>> {
    let effects = costume_effects(rewards);
    if effects.is_empty() {
        return None;
    }
    let mut options = vec![Wear::Effect, Wear::Nothing];
    options.extend(costumes.iter().cloned().map(Wear::Own));
    let lang = i18n::current();
    let mut list = column![
        text(t!("costume-choice-title")).size(size::TEXT_S),
        widgets::muted(
            if costumes.is_empty() {
                t!("costume-choice-hint-none")
            } else {
                t!("costume-choice-hint")
            },
            c
        ),
    ]
    .spacing(size::XS);
    for effect in effects {
        let chosen = rewards
            .costume_overrides
            .get(&effect.id)
            .and_then(|people| people.get(&p.fluxer_user_id));
        let (effect_id, person) = (effect.id.clone(), p.fluxer_user_id.clone());
        list = list.push(
            row![
                text(widgets::short(effect.name.get(lang), widgets::NAME_CHARS))
                    .width(Length::FillPortion(2)),
                pick_list(options.clone(), Some(Wear::of(chosen)), move |w: Wear| {
                    Message::Roster(RosterMsg::Costume(
                        effect_id.clone(),
                        person.clone(),
                        w.choice(),
                    ))
                })
                .padding(size::S)
                .width(Length::FillPortion(3)),
            ]
            .spacing(size::M)
            .align_y(iced::Alignment::Center),
        );
    }
    Some(list.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_turn_into_the_choice_the_server_keeps() {
        assert_eq!(Wear::Effect.choice(), None);
        let none = Wear::Nothing.choice();
        assert_eq!(Wear::of(none.as_ref()), Wear::Nothing);
        let frog = Wear::Own("frog".into()).choice();
        assert_eq!(Wear::of(frog.as_ref()), Wear::Own("frog".into()));
        assert_eq!(Wear::of(None), Wear::Effect);
    }
}
