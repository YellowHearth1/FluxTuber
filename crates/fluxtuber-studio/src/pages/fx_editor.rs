//! The manual effect editor's page: the layer list, the timeline sketch, the selected layer's
//! fields and its JSON, and what the checker finds wrong.

use fluxtuber_format::effect::EASINGS;
use iced::widget::{Space, column, container, row, text, text_editor};
use iced::{Alignment, Element, Length};

use crate::app::{App, FxEditor, FxMsg, Message, fx_fields, fx_is_text};
use crate::fx_layers::{self, Branch, KINDS, LayerPath, Row};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Kind, Pick, picks};

use super::effect_weight;

/// Text styles a text layer can have.
const STYLES: [&str; 3] = ["caption", "bubble", "big"];

/// Longest layer name the layer list shows.
const LIST_CHARS: usize = 26;

/// Timeline bars are drawn in this many parts of the longest layer's end.
const TIMELINE_PARTS: f64 = 200.0;

fn msg(m: FxMsg) -> Message {
    Message::Fx(m)
}

fn kind_name(kind: &'static str) -> String {
    match kind {
        "motion" => t!("fx-kind-motion"),
        "sprite" => t!("fx-kind-sprite"),
        "throw" => t!("fx-kind-throw"),
        "text" => t!("fx-kind-text"),
        "sound" => t!("fx-kind-sound"),
        "costume" => t!("fx-kind-costume"),
        _ => kind.to_owned(),
    }
}

/// A kind read from a manifest, named in words where it is one of the six.
fn any_kind_name(kind: &str) -> String {
    KINDS
        .iter()
        .find(|k| **k == kind)
        .map_or_else(|| kind.to_owned(), |k| kind_name(k))
}

fn branch_name(branch: Branch) -> String {
    match branch {
        Branch::OnHit => t!("fx-on-hit"),
        Branch::OnMiss => t!("fx-on-miss"),
    }
}

fn field_name(key: &str) -> String {
    match key {
        "label" => t!("fx-f-label"),
        "at_ms" => t!("fx-f-at"),
        "duration_ms" => t!("fx-f-duration"),
        "easing" => t!("fx-f-easing"),
        "part" => t!("fx-f-part"),
        "image" => t!("fx-f-image"),
        "count" => t!("fx-f-count"),
        "every_ms" => t!("fx-f-every"),
        "flight_ms" => t!("fx-f-flight"),
        "arc" => t!("fx-f-arc"),
        "spin_deg" => t!("fx-f-spin"),
        "hit_chance" => t!("fx-f-chance"),
        "text" => t!("fx-f-text"),
        "style" => t!("fx-f-style"),
        "file" => t!("fx-f-file"),
        "volume" => t!("fx-f-volume"),
        _ => key.to_owned(),
    }
}

fn style_name(style: &'static str) -> String {
    match style {
        "caption" => t!("fx-style-caption"),
        "bubble" => t!("fx-style-bubble"),
        _ => t!("fx-style-big"),
    }
}

/// A picture or sound path in words: built-in shapes by name, files by their path.
fn media_name(path: &str) -> String {
    match path.strip_prefix("builtin:") {
        Some(shape) => crate::effect_template::SHAPES
            .iter()
            .find(|s| **s == shape)
            .map_or_else(|| path.to_owned(), |s| super::effect_wizard::shape_name(s)),
        None => path.to_owned(),
    }
}

/// One line of the layer list.
fn layer_line<'a>(line: &Row, fx: &FxEditor, app: &App) -> Element<'a, Message> {
    let c = app.colors();
    let indent = Space::new().width(f32::from(line.depth) * size::M);
    if let Some(branch) = line.heading {
        return row![indent, widgets::muted(branch_name(branch), c)].into();
    }
    let mut words = any_kind_name(&line.kind);
    if !line.label.is_empty() {
        words = format!("{words}: {}", line.label);
    }
    if !line.enabled {
        words = format!("{words} ({})", t!("fx-off"));
    }
    // The list is narrow and button labels do not wrap.
    let words = widgets::short(&words, LIST_CHARS - usize::from(line.depth) * 2);
    let selected = fx.selected == Some(line.path);
    row![
        indent,
        widgets::button_with(
            words,
            Some(msg(FxMsg::Select(line.path))),
            Kind::Menu { selected },
            c,
        ),
    ]
    .into()
}

fn layers_card<'a>(fx: &'a FxEditor, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut list = column![widgets::heading(t!("fx-layers"))].spacing(size::XS);
    for line in fx_layers::rows(&fx.manifest) {
        list = list.push(layer_line(&line, fx, app));
    }
    let chosen = fx.selected.is_some();
    let on = |m: FxMsg| chosen.then_some(msg(m));
    list = list.push(widgets::actions(vec![
        widgets::secondary(t!("fx-up"), on(FxMsg::Up), c),
        widgets::secondary(t!("fx-down"), on(FxMsg::Down), c),
        widgets::secondary(t!("fx-toggle"), on(FxMsg::Toggle), c),
        widgets::secondary(t!("fx-duplicate"), on(FxMsg::Duplicate), c),
        widgets::danger(t!("fx-remove"), on(FxMsg::Remove), c),
    ]));
    list = list.push(widgets::choose(
        t!("fx-add-kind"),
        picks(&KINDS, kind_name),
        fx.add_kind,
        |k| msg(FxMsg::AddKind(k)),
    ));
    let mut adds = vec![widgets::secondary(
        t!("fx-add"),
        Some(msg(FxMsg::Add(None))),
        c,
    )];
    // Inside a throw: layers for when it lands and when it misses.
    let throw = fx.selected.filter(|p| {
        p.child.is_none()
            && fx_layers::get(&fx.manifest, *p).and_then(|l| l.get("kind"))
                == Some(&serde_json::json!("throw"))
    });
    if let Some(path) = throw {
        for branch in [Branch::OnHit, Branch::OnMiss] {
            adds.push(widgets::secondary(
                t!("fx-add-into", branch = branch_name(branch)),
                Some(msg(FxMsg::Add(Some((path.top, branch))))),
                c,
            ));
        }
    }
    list = list.push(widgets::actions(adds));
    widgets::card(list, c)
}

/// A pick list over words, keeping a value that is not among them as it is.
fn word_choice<'a>(
    key: &'static str,
    current: &str,
    options: Vec<Pick<String>>,
) -> Element<'a, Message> {
    let mut options = options;
    if !current.is_empty() && !options.iter().any(|p| p.value == current) {
        options.push(Pick {
            value: current.to_owned(),
            label: media_name(current),
        });
    }
    widgets::choose(field_name(key), options, current.to_owned(), move |v| {
        msg(FxMsg::Text(key, v))
    })
}

fn named(values: Vec<String>) -> Vec<Pick<String>> {
    values
        .into_iter()
        .map(|value| Pick {
            label: media_name(&value),
            value,
        })
        .collect()
}

fn field<'a>(key: &'static str, fx: &'a FxEditor) -> Element<'a, Message> {
    let word = fx.word(key);
    let word = word.as_str();
    match key {
        "image" => word_choice(key, word, named(fx.pictures())),
        "file" => word_choice(key, word, named(fx.sounds())),
        "easing" => word_choice(
            key,
            if word.is_empty() { "linear" } else { word },
            EASINGS
                .iter()
                .map(|e| Pick {
                    value: (*e).to_owned(),
                    label: (*e).to_owned(),
                })
                .collect(),
        ),
        "style" => word_choice(
            key,
            if word.is_empty() { "caption" } else { word },
            STYLES
                .iter()
                .map(|s| Pick {
                    value: (*s).to_owned(),
                    label: style_name(s),
                })
                .collect(),
        ),
        _ if fx_is_text(key) => widgets::field(
            field_name(key),
            word,
            move |v| msg(FxMsg::Text(key, v)),
            None,
            false,
        ),
        _ => widgets::field(
            field_name(key),
            fx.typed.get(key).map_or("", String::as_str),
            move |v| msg(FxMsg::Number(key, v)),
            None,
            false,
        ),
    }
}

fn properties_card<'a>(fx: &'a FxEditor, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let layer = fx.selected.and_then(|p| fx_layers::get(&fx.manifest, p));
    let Some(layer) = layer else {
        return widgets::card(widgets::muted(t!("fx-pick-layer"), c), c);
    };
    let kind = layer
        .get("kind")
        .and_then(|k| k.as_str())
        .unwrap_or_default();
    let mut part = column![widgets::heading(any_kind_name(kind))].spacing(size::S);
    for key in ["label", "at_ms"]
        .into_iter()
        .chain(fx_fields(kind).iter().copied())
    {
        part = part.push(field(key, fx));
    }
    part = part.push(widgets::muted(t!("fx-number-hint"), c));
    widgets::card(part, c)
}

fn json_card<'a>(fx: &'a FxEditor, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut part = column![
        widgets::heading(t!("fx-json")),
        widgets::muted(t!("fx-json-hint"), c),
        text_editor(&fx.json)
            .on_action(|a| msg(FxMsg::Json(a)))
            .height(Length::Fixed(220.0))
            .size(size::TEXT_S)
            .padding(size::S),
        widgets::actions(vec![widgets::secondary(
            t!("fx-json-apply"),
            fx.selected.map(|_| msg(FxMsg::ApplyJson)),
            c,
        )]),
    ]
    .spacing(size::S);
    if let Some(error) = &fx.json_error {
        part = part.push(text(error.clone()).size(size::TEXT_S).color(c.danger));
    }
    widgets::card(part, c)
}

/// Bars for when each layer runs, in proportion. Layers inside a throw start when it lands.
fn timeline_card<'a>(fx: &'a FxEditor, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut bars: Vec<(LayerPath, String, f64, f64)> = Vec::new();
    for line in fx_layers::rows(&fx.manifest) {
        if line.heading.is_some() {
            continue;
        }
        let Some(layer) = fx_layers::get(&fx.manifest, line.path) else {
            continue;
        };
        let (mut start, length) = fx_layers::span(layer);
        let parent = line
            .path
            .child
            .and_then(|_| fx_layers::get(&fx.manifest, LayerPath::top(line.path.top)));
        if let Some(parent) = parent {
            let (at, flight) = fx_layers::span(parent);
            start += at + flight;
        }
        let name = if line.label.is_empty() {
            any_kind_name(&line.kind)
        } else {
            line.label.clone()
        };
        bars.push((line.path, name, start, length.max(50.0)));
    }
    let end = bars.iter().map(|b| b.2 + b.3).fold(1.0, f64::max);
    // Each part of the bar as a share of the whole, at least 1 so short layers still show.
    let parts = |ms: f64| -> u16 { ((ms / end * TIMELINE_PARTS).round() as u16).max(1) };
    let mut part = column![
        widgets::heading(t!("fx-timeline")),
        widgets::muted(
            t!(
                "fx-timeline-length",
                seconds = format!("{:.1}", end / 1000.0)
            ),
            c
        ),
    ]
    .spacing(size::XS);
    for (path, name, start, length) in bars {
        let selected = fx.selected == Some(path);
        let colour = if selected { c.accent } else { c.border };
        let bar = container(Space::new())
            .height(Length::Fixed(size::M))
            .width(Length::FillPortion(parts(length)))
            .style(move |_| container::Style {
                background: Some(colour.into()),
                ..container::Style::default()
            });
        let rest = (end - start - length).max(0.0);
        let mut track = row![].align_y(Alignment::Center);
        if start > 0.0 {
            track = track.push(Space::new().width(Length::FillPortion(parts(start))));
        }
        track = track.push(bar);
        if rest > 0.0 {
            track = track.push(Space::new().width(Length::FillPortion(parts(rest))));
        }
        part = part.push(
            row![
                container(text(widgets::short(&name, 18)).size(size::TEXT_S))
                    .width(Length::Fixed(150.0)),
                track.width(Length::Fill),
            ]
            .spacing(size::S)
            .align_y(Alignment::Center),
        );
    }
    widgets::card(part, c)
}

fn problems_card<'a>(fx: &FxEditor, app: &App) -> Element<'a, Message> {
    let c = app.colors();
    let problems = fx.problems();
    if problems.is_empty() {
        let weight = fx.weight();
        let line = t!("fx-weight", weight = effect_weight::word(weight.weight));
        let part = column![widgets::muted(t!("fx-ok"), c), widgets::muted(line, c)]
            .extend(effect_weight::hint(&weight, c))
            .spacing(size::XS);
        return widgets::card(part, c);
    }
    let mut part = column![widgets::heading(t!("fx-problems"))].spacing(size::XS);
    for problem in problems.into_iter().take(8) {
        part = part.push(text(problem).size(size::TEXT_S).color(c.danger));
    }
    widgets::card(part, c)
}

fn top_buttons<'a>(fx: &FxEditor, app: &App) -> Element<'a, Message> {
    let c = app.colors();
    let can_save = fx.changed() && !fx.saving && fx.problems().is_empty();
    let mut buttons = vec![
        widgets::primary(t!("fx-save"), can_save.then_some(msg(FxMsg::Save)), c),
        widgets::secondary(t!("fx-undo"), fx.can_undo().then_some(msg(FxMsg::Undo)), c),
        widgets::secondary(t!("fx-redo"), fx.can_redo().then_some(msg(FxMsg::Redo)), c),
    ];
    if fx.confirm_close {
        buttons.push(widgets::danger(
            t!("fx-close-anyway"),
            Some(msg(FxMsg::Close)),
            c,
        ));
    } else {
        let close = if fx.changed() {
            Message::Escape
        } else {
            msg(FxMsg::Close)
        };
        buttons.push(widgets::secondary(t!("fx-close"), Some(close), c));
    }
    widgets::actions(buttons)
}

pub fn view<'a>(fx: &'a FxEditor, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut page = column![
        widgets::title(t!("fx-title")),
        widgets::muted(t!("fx-intro"), c),
        top_buttons(fx, app),
    ]
    .spacing(size::M);
    if fx.confirm_close {
        page = page.push(widgets::muted(t!("fx-unsaved"), c));
    }
    let name = fx.name();
    page = page.push(widgets::field(
        t!("fx-name"),
        &name,
        |v| msg(FxMsg::Name(v)),
        None,
        false,
    ));
    page = page.push(
        row![
            container(layers_card(fx, app)).width(Length::FillPortion(2)),
            column![properties_card(fx, app), json_card(fx, app)]
                .spacing(size::M)
                .width(Length::FillPortion(3)),
        ]
        .spacing(size::M),
    );
    page.push(timeline_card(fx, app))
        .push(problems_card(fx, app))
        .width(Length::Fill)
        .into()
}
