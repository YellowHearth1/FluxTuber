//! Guide page: what to draw, at what size, and where to put it, one step at a time.

use iced::Element;
use iced::widget::{checkbox, column};

use fluxtuber_format::builder::CANVAS_PRESETS;

use crate::app::{App, EditorMsg, Message, RosterMsg};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets;

/// Number of guide steps.
pub const STEPS: usize = 6;

/// The step about the canvas; it offers the drawing template.
const TEMPLATE_STEP: usize = 1;
/// The step that tells how to bring the drawing in; it opens a file or the editor.
const EDITOR_STEP: usize = 4;

fn step_text(n: usize) -> (String, String) {
    match n {
        0 => (t!("guide-1-title"), t!("guide-1-body")),
        1 => (t!("guide-2-title"), t!("guide-2-body")),
        2 => (t!("guide-3-title"), t!("guide-3-body")),
        3 => (t!("guide-4-title"), t!("guide-4-body")),
        4 => (t!("guide-5-title"), t!("guide-5-body")),
        _ => (t!("guide-6-title"), t!("guide-6-body")),
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let n = app.guide_step.min(STEPS - 1);
    let (shown, total) = (n as u64 + 1, STEPS as u64);
    let (title, body) = step_text(n);
    let back = (n > 0).then(|| Message::GuideStep(n - 1));
    let next = (n + 1 < STEPS).then(|| Message::GuideStep(n + 1));
    let mut nav = vec![widgets::secondary(t!("back"), back, c)];
    if n == EDITOR_STEP {
        nav.push(widgets::secondary(
            t!("library-choose"),
            Some(Message::Roster(RosterMsg::ChooseFile)),
            c,
        ));
        nav.push(widgets::secondary(
            t!("library-editor"),
            Some(Message::Editor(EditorMsg::Open)),
            c,
        ));
    }
    nav.push(if next.is_some() {
        widgets::primary(t!("next"), next, c)
    } else {
        widgets::primary(
            t!("guide-to-avatars"),
            Some(Message::Go(super::Page::Avatars)),
            c,
        )
    });
    let template = (n == TEMPLATE_STEP).then(|| {
        widgets::card(
            column![
                widgets::muted(
                    if app.template_simple {
                        t!("guide-template-hint-simple")
                    } else {
                        t!("guide-template-hint")
                    },
                    c
                ),
                checkbox(app.template_simple)
                    .label(t!("guide-template-simple"))
                    .on_toggle(Message::TemplateSimple),
                widgets::choose(
                    t!("guide-template-size"),
                    widgets::picks(&CANVAS_PRESETS, super::avatar_editor::canvas_name),
                    app.template_side,
                    Message::TemplateSide,
                ),
                widgets::muted(t!("ed-canvas-hint"), c),
                widgets::secondary(t!("guide-template-button"), Some(Message::SaveTemplate), c),
            ]
            .spacing(size::S),
            c,
        )
    });
    column![
        widgets::title(t!("guide-title")),
        widgets::muted(t!("guide-progress", step = shown, total = total), c),
        widgets::card(
            column![widgets::heading(title), widgets::body(body)].spacing(size::S),
            c,
        ),
        widgets::actions(nav),
    ]
    .push(template)
    .push(widgets::card(
        column![
            widgets::muted(t!("guide-ai-hint"), c),
            widgets::secondary(
                t!("guide-ai-copy"),
                Some(Message::CopyText(t!("guide-ai-prompt"))),
                c,
            ),
        ]
        .spacing(size::S),
        c,
    ))
    .spacing(size::M)
    .into()
}
