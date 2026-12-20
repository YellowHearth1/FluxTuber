//! «Костюми» of one avatar: the costumes in its file, and a short form to add one from
//! pictures drawn in another program.

use iced::widget::{column, container, image, row};
use iced::{Alignment, Element, Length};

use crate::app::{App, Chosen, CostumeTarget, Costumes, CostumesMsg, Message};
use crate::costume_edit::STATES;
use crate::i18n::t;
use crate::theme::size;
use crate::widgets::{self, Pick};

/// Side of the small copies.
const THUMB: f32 = 56.0;

fn msg(m: CostumesMsg) -> Message {
    Message::Costumes(m)
}

fn state_name(index: usize) -> String {
    match index {
        0 => t!("costumes-idle"),
        1 => t!("costumes-talk"),
        2 => t!("costumes-blink"),
        _ => t!("costumes-talk-blink"),
    }
}

fn small<'a>(handle: Option<&image::Handle>) -> Element<'a, Message> {
    match handle {
        Some(h) => image(h.clone()).width(THUMB).height(THUMB).into(),
        None => container(iced::widget::Space::new())
            .width(THUMB)
            .height(THUMB)
            .into(),
    }
}

/// The costumes already in the file, each with a small copy and a delete button.
fn saved_list<'a>(c: &'a Costumes, app: &'a App) -> Element<'a, Message> {
    let colors = app.colors();
    let Some(archive) = &c.archive else {
        return widgets::status(t!("loading"), widgets::Tone::Wait, colors);
    };
    if archive.manifest.costumes.is_empty() {
        return widgets::muted(t!("costumes-none"), colors);
    }
    let mut list = column![].spacing(size::S);
    for costume in &archive.manifest.costumes {
        let picture = costume
            .frames
            .as_ref()
            .map(|f| f.idle.clone())
            .or_else(|| costume.parts.values().next().cloned())
            .and_then(|path| c.thumbs.get(&path));
        let shown = costume
            .label
            .clone()
            .unwrap_or_else(|| costume.name.clone());
        let what = if costume.frames.is_some() {
            t!("costumes-whole")
        } else {
            t!("costumes-parts", count = costume.parts.len())
        };
        let name = costume.name.clone();
        let mut line = row![
            small(picture),
            container(
                column![
                    widgets::body(widgets::short(&shown, widgets::NAME_CHARS)),
                    widgets::muted(format!("{what} · {}", costume.name), colors),
                ]
                .spacing(size::XS)
            )
            .width(Length::Fill),
        ]
        .spacing(size::M)
        .align_y(Alignment::Center);
        if c.confirm_delete.as_deref() == Some(costume.name.as_str()) {
            line = line
                .push(widgets::danger(
                    t!("effects-delete-sure"),
                    (!c.saving).then(|| msg(CostumesMsg::Delete(name))),
                    colors,
                ))
                .push(widgets::secondary(
                    t!("effects-keep"),
                    Some(msg(CostumesMsg::KeepIt)),
                    colors,
                ));
        } else {
            line = line.push(widgets::danger(
                t!("effects-delete"),
                Some(msg(CostumesMsg::AskDelete(name))),
                colors,
            ));
        }
        list = list.push(line);
    }
    list.into()
}

/// One picture place in the form: its name, the chosen file, and the buttons to pick one.
fn picture_line<'a>(
    label: String,
    chosen: Option<&'a Chosen>,
    target: CostumeTarget,
    index: usize,
    c: &'a Costumes,
    app: &'a App,
) -> Element<'a, Message> {
    let colors = app.colors();
    let mut line = row![
        small(chosen.and_then(|p| p.thumb.as_ref())),
        container(
            column![
                widgets::body(label),
                widgets::muted(
                    chosen.map_or_else(|| t!("costumes-no-file"), |p| p.file_name.clone()),
                    colors
                ),
            ]
            .spacing(size::XS)
        )
        .width(Length::Fill),
    ]
    .spacing(size::M)
    .align_y(Alignment::Center);
    if c.picker.is_some() {
        line = line.push(widgets::secondary(
            t!("costumes-choose"),
            Some(msg(CostumesMsg::Choose(target))),
            colors,
        ));
    } else {
        let ready = !c.path.trim().is_empty();
        line = line.push(widgets::secondary(
            t!("costumes-use-path"),
            ready.then(|| msg(CostumesMsg::UsePath(target))),
            colors,
        ));
    }
    if chosen.is_some() {
        line = line.push(widgets::secondary(
            t!("costumes-forget"),
            Some(msg(CostumesMsg::Forget(target, index))),
            colors,
        ));
    }
    line.into()
}

/// The form for a new costume.
fn add_form<'a>(c: &'a Costumes, app: &'a App) -> Element<'a, Message> {
    let colors = app.colors();
    let mut form = column![
        widgets::heading(t!("costumes-add")),
        widgets::muted(t!("costumes-add-hint"), colors),
        widgets::field(
            t!("costumes-label"),
            &c.label,
            |v| msg(CostumesMsg::Label(v)),
            None,
            false
        ),
    ]
    .spacing(size::M);
    if c.picker.is_none() {
        form = form.push(widgets::field(
            t!("library-path"),
            &c.path,
            |v| msg(CostumesMsg::Path(v)),
            None,
            false,
        ));
    }
    for (index, _) in STATES.iter().enumerate() {
        form = form.push(picture_line(
            state_name(index),
            c.frames[index].as_ref(),
            CostumeTarget::Frame(index),
            index,
            c,
            app,
        ));
    }
    let parts = c.rig_parts();
    if !parts.is_empty() {
        form = form.push(widgets::muted(t!("costumes-parts-hint"), colors));
        let options: Vec<Pick<String>> = parts
            .iter()
            .map(|(id, shown)| Pick {
                value: id.clone(),
                label: widgets::short(shown, widgets::NAME_CHARS),
            })
            .collect();
        form = form.push(widgets::choose(
            t!("costumes-part"),
            options,
            c.part.clone().unwrap_or_default(),
            |p| msg(CostumesMsg::Part(p)),
        ));
        if c.part.is_some() {
            form = form.push(picture_line(
                t!("costumes-part-picture"),
                None,
                CostumeTarget::Part,
                0,
                c,
                app,
            ));
        }
        for (index, (part, chosen)) in c.parts.iter().enumerate() {
            let shown = parts
                .iter()
                .find(|(id, _)| id == part)
                .map_or(part.as_str(), |(_, s)| s.as_str());
            form = form.push(picture_line(
                shown.to_owned(),
                Some(chosen),
                CostumeTarget::Part,
                index,
                c,
                app,
            ));
        }
    }
    form.push(widgets::actions(vec![widgets::primary(
        t!("costumes-save"),
        c.ready().then(|| msg(CostumesMsg::Add)),
        colors,
    )]))
    .into()
}

pub fn view<'a>(c: &'a Costumes, app: &'a App) -> Element<'a, Message> {
    let colors = app.colors();
    let mut part = column![
        widgets::heading(t!("costumes-title")),
        widgets::muted(t!("costumes-intro"), colors),
        saved_list(c, app),
    ]
    .spacing(size::M);
    if c.archive.is_some() {
        part = part.push(add_form(c, app));
    }
    widgets::card(part, colors)
}
