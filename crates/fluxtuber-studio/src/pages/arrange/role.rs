//! When the chosen part shows (its role) and, for a talking mouth, which vowel it is drawn for.

use fluxtuber_format::builder::LayerRole;
use fluxtuber_format::{Part, Vowel};
use iced::widget::{column, pick_list, text};
use iced::{Element, Length};

use super::msg;
use crate::app::{ArrangeMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

/// When the chosen part shows. A part whose settings match no single role shows an empty
/// choice until one is picked.
pub(super) fn pick<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let options = widgets::picks(&LayerRole::ALL, crate::pages::avatar_editor::role_name);
    let now = LayerRole::of(part);
    let chosen = options.iter().find(|p| Some(p.value) == now).cloned();
    column![
        text(t!("ed-layer-role")).size(size::TEXT_S),
        pick_list(options, chosen, |p: widgets::Pick<LayerRole>| {
            msg(ArrangeMsg::Role(p.value))
        })
        .padding(size::S)
        .width(Length::Fill),
    ]
    .push(now.map(|r| widgets::muted(role_hint(r), c)))
    .push((now == Some(LayerRole::MouthOpen)).then(|| vowel(part, c)))
    .spacing(size::XS)
    .into()
}

/// Which vowel a talking mouth is drawn for, or none for the plain talking mouth.
fn vowel<'a>(part: &Part, c: Colors) -> Element<'a, Message> {
    let mut options = vec![widgets::Pick {
        value: None,
        label: t!("arrange-vowel-none"),
    }];
    options.extend(Vowel::ALL.map(|v| widgets::Pick {
        value: Some(v),
        label: t!("arrange-vowel-one", vowel = vowel_letter(v)),
    }));
    let chosen = options.iter().find(|p| p.value == part.vowel).cloned();
    column![
        text(t!("arrange-vowel")).size(size::TEXT_S),
        pick_list(options, chosen, |p: widgets::Pick<Option<Vowel>>| {
            msg(ArrangeMsg::Vowel(p.value))
        })
        .padding(size::S)
        .width(Length::Fill),
        widgets::muted(t!("arrange-vowel-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}

/// A vowel as the window's language writes it.
pub(crate) fn vowel_letter(v: Vowel) -> String {
    match v {
        Vowel::A => t!("vowel-a"),
        Vowel::I => t!("vowel-i"),
        Vowel::U => t!("vowel-u"),
        Vowel::E => t!("vowel-e"),
        Vowel::O => t!("vowel-o"),
    }
}

/// What a role does and which movements suit parts with it.
fn role_hint(role: LayerRole) -> String {
    match role {
        LayerRole::Always => t!("arrange-role-hint-always"),
        LayerRole::MouthOpen => t!("arrange-role-hint-mouth-open"),
        LayerRole::MouthClosed => t!("arrange-role-hint-mouth-closed"),
        LayerRole::EyesOpen => t!("arrange-role-hint-eyes-open"),
        LayerRole::EyesClosed => t!("arrange-role-hint-eyes-closed"),
        LayerRole::MicOff => t!("arrange-role-hint-mic-off"),
        LayerRole::SoundOff => t!("arrange-role-hint-sound-off"),
        LayerRole::Scream => t!("arrange-role-hint-scream"),
    }
}
