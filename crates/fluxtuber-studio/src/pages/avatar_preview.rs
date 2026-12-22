//! Pictures in the avatar editor: a small copy beside each frame and layer, and a preview of
//! the whole avatar that can talk, blink and have its microphone or sound turned off, picked
//! the same way the overlay picks them.

use fluxtuber_format::builder::Picture;
use iced::widget::{Stack, checkbox, column, container, image, row};
use iced::{Alignment, Background, Border, ContentFit, Element, Length};

use crate::app::{App, EditorForm, EditorMsg, Look, Message, Voice, preview_frame, preview_layers};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, picks};

/// Side of the small copy beside a frame or layer.
const THUMB: f32 = 64.0;
/// Side of the preview.
const STAGE: f32 = 192.0;

fn msg(m: EditorMsg) -> Message {
    Message::Editor(m)
}

/// A square with a thin border; the pictures are drawn on it.
fn frame_box<'a>(content: Element<'a, Message>, side: f32, c: Colors) -> Element<'a, Message> {
    container(content)
        .width(side)
        .height(side)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(c.surface_alt)),
            border: Border {
                color: c.border,
                width: 1.0,
                radius: size::RADIUS.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn picture<'a>(form: &EditorForm, p: &Picture, side: f32) -> Option<Element<'a, Message>> {
    let handle = form.thumbs.get(p)?.clone();
    Some(
        image(handle)
            .width(side)
            .height(side)
            .content_fit(ContentFit::Contain)
            .into(),
    )
}

/// A frame's or layer's small copy (an empty square while there is none) beside its words.
pub fn with_thumb<'a>(
    form: &EditorForm,
    p: Option<&Picture>,
    words: Element<'a, Message>,
    c: Colors,
) -> Element<'a, Message> {
    let inner = p
        .and_then(|p| picture(form, p, THUMB))
        .unwrap_or_else(|| column![].into());
    row![
        frame_box(inner, THUMB, c),
        container(words).width(Length::Fill)
    ]
    .spacing(size::M)
    .align_y(Alignment::Center)
    .into()
}

/// Screaming is loud talking, so ticking it ticks «Говорить» too; unticking leaves it.
fn talking_for(screaming: bool, talking: bool) -> bool {
    screaming || talking
}

fn voice_name(v: Voice) -> String {
    match v {
        Voice::On => t!("ed-preview-mic-on"),
        Voice::Muted => t!("ed-preview-mic-off"),
        Voice::Deafened => t!("ed-preview-sound-off"),
    }
}

/// The preview card. Layers are stacked bottom first; every layer covers the whole canvas, so
/// their small copies line up the same way the full pictures do.
pub fn card<'a>(app: &'a App, form: &'a EditorForm) -> Element<'a, Message> {
    let c = app.colors();
    let d = &form.draft;
    let look = form.look;
    let shown: Vec<&Picture> = if d.layered {
        preview_layers(d, look)
            .into_iter()
            .map(|l| &l.picture)
            .collect()
    } else {
        preview_frame(d, look).into_iter().collect()
    };
    let pictures: Vec<Element<'a, Message>> = shown
        .into_iter()
        .filter_map(|p| picture(form, p, STAGE))
        .collect();
    let empty = pictures.is_empty();
    let stage = frame_box(Stack::with_children(pictures).into(), STAGE, c);
    let mut controls = column![
        checkbox(look.talking)
            .label(t!("ed-preview-talking"))
            .on_toggle(move |talking| msg(EditorMsg::Look(Look { talking, ..look }))),
        checkbox(look.blinking)
            .label(t!("ed-preview-blinking"))
            .on_toggle(move |blinking| msg(EditorMsg::Look(Look { blinking, ..look }))),
        checkbox(look.screaming)
            .label(t!("ed-preview-screaming"))
            .on_toggle(move |screaming| msg(EditorMsg::Look(Look {
                screaming,
                talking: talking_for(screaming, look.talking),
                ..look
            }))),
        widgets::choose(
            t!("ed-preview-voice"),
            picks(&[Voice::On, Voice::Muted, Voice::Deafened], voice_name),
            look.voice,
            move |voice| msg(EditorMsg::Look(Look { voice, ..look }))
        ),
    ]
    .spacing(size::M)
    .width(Length::Fill);
    if empty {
        controls = controls.push(widgets::muted(t!("ed-preview-empty"), c));
    }
    widgets::card(
        column![
            widgets::heading(t!("ed-preview")),
            row![stage, controls].spacing(size::L),
        ]
        .spacing(size::M),
        c,
    )
}
