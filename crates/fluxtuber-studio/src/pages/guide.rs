//! Guide page: what to draw, at what size, and where to put it, one step at a time.

use iced::Element;
use iced::widget::column;

use crate::app::{App, EditorMsg, Message};
use crate::i18n::t;
use crate::theme::size;
use crate::widgets;

/// Number of guide steps.
pub const STEPS: usize = 6;

/// The step that tells how to put the pictures together; it also opens the editor.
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
    column![
        widgets::title(t!("guide-title")),
        widgets::muted(t!("guide-progress", step = shown, total = total), c),
        widgets::card(
            column![widgets::heading(title), widgets::body(body)].spacing(size::S),
            c,
        ),
        widgets::actions(nav),
        widgets::card(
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
        ),
    ]
    .spacing(size::M)
    .into()
}
