//! "Ефекти": every effect the server can play, with buttons to try it on stream, save its file
//! and delete the streamer's own ones, and the ways to add an effect file.

use fluxtuber_format::effect::{Heaviest, Weight, WeightReport};
use fluxtuber_redeems::EffectId;
use iced::Element;
use iced::widget::{column, row};

use crate::api::{EffectSummary, Force};
use crate::app::{App, EffectsMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Pick, Tone, picks};

fn msg(m: EffectsMsg) -> Message {
    Message::Effects(m)
}

fn force_name(force: Force) -> String {
    match force {
        Force::Random => t!("effects-force-random"),
        Force::Hit => t!("effects-force-hit"),
        Force::Miss => t!("effects-force-miss"),
    }
}

/// Who "Спробувати" plays on, and how throws land.
fn try_options(app: &App) -> Element<'_, Message> {
    let people = app.data.as_ref().map_or(&[][..], |d| &d.participants[..]);
    let mut options = vec![Pick {
        value: None,
        label: t!("target-everyone"),
    }];
    options.extend(people.iter().map(|p| Pick {
        value: Some(p.fluxer_user_id.clone()),
        label: widgets::short(&p.display_name, widgets::NAME_CHARS),
    }));
    let who = widgets::choose(t!("effects-who"), options, app.effects.who.clone(), |v| {
        msg(EffectsMsg::Who(v))
    });
    let force = widgets::choose(
        t!("effects-force"),
        picks(&Force::ALL, force_name),
        app.effects.force,
        |f| msg(EffectsMsg::Force(f)),
    );
    row![who, force].spacing(size::M).into()
}

/// How many rules play this effect, in words.
fn used_by(effect: &EffectSummary, app: &App) -> usize {
    app.data.as_ref().map_or(0, |d| {
        d.rewards
            .rules
            .iter()
            .filter(|r| r.effect.as_str() == effect.id)
            .count()
    })
}

fn effect_card<'a>(effect: &EffectSummary, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let name = super::rule_editor::effect_name(
        &EffectId::new(effect.id.clone()),
        std::slice::from_ref(effect),
    );
    let rules = used_by(effect, app);
    let kind = if effect.builtin {
        t!("effects-builtin")
    } else {
        t!("effects-own")
    };
    let mut facts = if rules > 0 {
        format!("{kind} · {}", t!("effects-used", count = rules))
    } else {
        kind
    };
    if let Some(weight) = &effect.weight {
        facts = format!("{facts} · {}", weight_word(weight.weight));
    }
    let id = effect.id.clone();
    let mut buttons = vec![
        widgets::primary(t!("effects-try"), Some(msg(EffectsMsg::Try(id.clone()))), c),
        widgets::secondary(
            t!("effects-copy"),
            Some(msg(EffectsMsg::Copy(id.clone(), name.clone()))),
            c,
        ),
        widgets::secondary(
            t!("effects-export"),
            Some(msg(EffectsMsg::Export(id.clone()))),
            c,
        ),
    ];
    if !effect.builtin {
        buttons.insert(
            1,
            widgets::secondary(
                t!("effects-edit"),
                Some(Message::Fx(crate::app::FxMsg::Open(id.clone()))),
                c,
            ),
        );
        if app.effects.confirm_delete.as_deref() == Some(effect.id.as_str()) {
            buttons.push(widgets::danger(
                t!("effects-delete-sure"),
                Some(msg(EffectsMsg::Delete(id))),
                c,
            ));
            buttons.push(widgets::secondary(
                t!("effects-keep"),
                Some(msg(EffectsMsg::KeepIt)),
                c,
            ));
        } else {
            // An effect a rule plays can not go; the server says so too.
            let can = rules == 0;
            buttons.push(widgets::danger(
                t!("effects-delete"),
                can.then_some(msg(EffectsMsg::AskDelete(id))),
                c,
            ));
        }
    }
    // The name and its facts, with the buttons under them: five buttons beside a name squeeze
    // it to a letter per line.
    let line = column![
        column![
            widgets::body(widgets::short(&name, widgets::NAME_CHARS)),
            widgets::muted(facts, c),
        ]
        .extend(effect.weight.as_ref().and_then(|w| weight_hint(w, c)))
        .spacing(size::XS),
        widgets::actions(buttons),
    ]
    .spacing(size::S);
    widgets::card(line, c)
}

fn weight_word(weight: Weight) -> String {
    match weight {
        Weight::Light => t!("effects-weight-light"),
        Weight::Medium => t!("effects-weight-medium"),
        Weight::Heavy => t!("effects-weight-heavy"),
    }
}

/// What makes a medium or heavy effect so, in the colour of its weight (SPEC §7).
fn weight_hint<'a>(report: &WeightReport, c: Colors) -> Option<Element<'a, Message>> {
    let hint = match report.heaviest.as_ref()? {
        Heaviest::Picture {
            path,
            width,
            height,
            frames,
        } => {
            let file: &str = path.rsplit('/').next().unwrap_or(path);
            let (width, height, frames): (u32, u32, u32) = (*width, *height, *frames);
            t!(
                "effects-heavy-picture",
                file = file,
                width = width,
                height = height,
                frames = frames
            )
        }
        Heaviest::Layer {
            index,
            label,
            nodes,
        } => {
            let layer = if label.trim().is_empty() {
                let number: usize = index + 1;
                t!("effects-layer-number", number = number)
            } else {
                widgets::short(label, widgets::NAME_CHARS)
            };
            let count: u32 = *nodes;
            t!("effects-heavy-layer", layer = layer, count = count)
        }
        Heaviest::Filter { .. } => t!("effects-heavy-filter"),
    };
    let tone = if report.weight == Weight::Heavy {
        Tone::Bad
    } else {
        Tone::Wait
    };
    Some(widgets::status(hint, tone, c))
}

/// Adding an effect file: a hint, the file window's button and, where nothing else works,
/// a path field.
fn import_card(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let picker = crate::picker::Picker::installed();
    let drop = crate::picker::drop_works();
    let hint = match (drop, picker.is_some()) {
        (true, _) => t!("effects-drop"),
        (false, true) => t!("effects-choose-hint"),
        (false, false) => t!("effects-path-hint"),
    };
    let mut part =
        column![widgets::heading(t!("effects-add")), widgets::muted(hint, c)].spacing(size::M);
    if picker.is_some() {
        part = part.push(widgets::actions(vec![widgets::secondary(
            t!("effects-choose"),
            Some(msg(EffectsMsg::ChooseFile)),
            c,
        )]));
    }
    if app.prefs.mode == crate::prefs::Mode::Manual || (!drop && picker.is_none()) {
        let ready = !app.effects.path.trim().is_empty();
        part = part.push(widgets::field(
            t!("library-path"),
            &app.effects.path,
            |v| msg(EffectsMsg::Path(v)),
            ready.then_some(msg(EffectsMsg::ImportPath)),
            false,
        ));
        part = part.push(widgets::secondary(
            t!("library-import"),
            ready.then_some(msg(EffectsMsg::ImportPath)),
            c,
        ));
    }
    widgets::card(part, c)
}

pub fn view(app: &App) -> Element<'_, Message> {
    if let Some(fx) = &app.fx {
        return super::fx_editor::view(fx, app);
    }
    if let Some(wizard) = &app.wizard {
        return super::effect_wizard::view(wizard, app);
    }
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    let mut page = column![
        widgets::title(t!("effects-title")),
        widgets::muted(t!("effects-intro"), c),
        widgets::actions(vec![widgets::primary(
            t!("wiz-open"),
            Some(Message::Wizard(crate::app::WizardMsg::Open)),
            c,
        )]),
        try_options(app),
    ]
    .spacing(size::M);
    for effect in &data.rewards.effects {
        page = page.push(effect_card(effect, app));
    }
    page.push(import_card(app)).into()
}
