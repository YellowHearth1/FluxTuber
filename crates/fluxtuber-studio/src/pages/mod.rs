//! The screens. Each page is a pure function of the app state.

mod arrange;
mod avatar_editor;

pub(crate) use avatar_editor::role_name;
mod avatar_preview;
mod avatars;
mod checkup;
mod chroma;
mod collab;
mod costumes;
mod deck;
mod effect_weight;
mod effect_wizard;
mod effects;
mod face;
mod fx_editor;
mod join;
mod links;
mod looks;
mod mic;
mod obs;
mod points;
mod reward_log;
mod rewards;
mod room;
mod rule_editor;
mod rule_mood;
mod rule_trigger;
mod scenes;
mod settings;
mod start;
mod voice;

pub mod guide;

use iced::widget::{column, row};
use iced::{Element, Length};

use crate::api::ApiError;
use crate::app::{App, Conn, Message};
use crate::i18n::{self, t};
use crate::theme::size;
use crate::widgets::{self, Tone};

/// The pages in the side menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// What is set up and what to do next.
    Start,
    /// Fluxer bot and voice.
    Voice,
    /// The microphone, in the program or in the browser.
    Mic,
    /// The OBS link.
    Obs,
    /// Face tracking with a camera.
    Face,
    /// People and their avatars.
    Avatars,
    /// Tiles and key combinations that switch looks, the microphone and effects.
    Deck,
    /// Friends who sign in with Fluxer.
    Room,
    /// Viewer rewards.
    Rewards,
    /// What rewards can do.
    Effects,
    /// What to draw and how.
    Guide,
    /// Language, colours, autostart.
    Settings,
}

impl Page {
    /// Menu order: the order a beginner sets things up.
    pub const MENU: [Page; 12] = [
        Page::Start,
        Page::Voice,
        Page::Mic,
        Page::Face,
        Page::Obs,
        Page::Avatars,
        Page::Deck,
        Page::Room,
        Page::Rewards,
        Page::Effects,
        Page::Guide,
        Page::Settings,
    ];

    /// Reads `APP_START` names.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "start" => Page::Start,
            "voice" | "fluxer" => Page::Voice,
            "mic" => Page::Mic,
            "obs" => Page::Obs,
            "face" | "camera" => Page::Face,
            "avatars" => Page::Avatars,
            "deck" | "pult" => Page::Deck,
            "room" => Page::Room,
            "rewards" => Page::Rewards,
            "effects" => Page::Effects,
            "guide" => Page::Guide,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

/// The menu text for a page.
pub fn menu_label(page: Page) -> String {
    match page {
        Page::Start => t!("page-start"),
        Page::Voice => t!("page-voice"),
        Page::Mic => t!("page-mic"),
        Page::Obs => t!("page-obs"),
        Page::Face => t!("page-face"),
        Page::Avatars => t!("page-avatars"),
        Page::Deck => t!("page-deck"),
        Page::Room => t!("page-room"),
        Page::Rewards => t!("page-rewards"),
        Page::Effects => t!("page-effects"),
        Page::Guide => t!("page-guide"),
        Page::Settings => t!("page-settings"),
    }
}

/// A server error in plain words.
pub fn error_text(error: &ApiError) -> String {
    let id = format!("error-{}", error.code.replace('_', "-"));
    if i18n::LOADER.has(&id) {
        // A message may name what went wrong with `{ $detail }`; the others leave it out.
        let args = std::collections::HashMap::from([("detail", error.detail.clone())]);
        i18n::LOADER.get_args(&id, args)
    } else {
        t!("error-other", detail = error.detail.clone())
    }
}

/// The page shown now, with the error or notice line above it.
pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let mut page = column![].spacing(size::L).width(Length::Fill);
    if let Some(error) = &app.error {
        page = page.push(widgets::card(
            row![
                // Fills the row, so a long error wraps instead of pushing the button out.
                iced::widget::container(widgets::status(error_text(error), Tone::Bad, c))
                    .width(Length::Fill),
                widgets::secondary(t!("dismiss"), Some(Message::Dismiss), c),
            ]
            .spacing(size::M),
            c,
        ));
    } else if let Some(notice) = &app.notice {
        page = page.push(widgets::status(notice.clone(), Tone::Good, c));
    }
    if let Some(undo) = &app.undo {
        page = page.push(widgets::card(
            row![
                iced::widget::container(widgets::body(undo.line())).width(Length::Fill),
                widgets::secondary(t!("undo-button"), Some(Message::UndoDelete), c),
            ]
            .spacing(size::M)
            .align_y(iced::Alignment::Center),
            c,
        ));
    }
    let needs_server = !matches!(app.page, Page::Guide | Page::Settings);
    let body = match (&app.conn, needs_server) {
        (Conn::Starting, true) => widgets::status(t!("server-starting"), Tone::Wait, c),
        (Conn::Offline(e), true) => offline(e, app),
        _ => match app.page {
            Page::Start => start::view(app),
            Page::Voice => voice::view(app),
            Page::Mic => mic::view(app),
            Page::Obs => obs::view(app),
            Page::Face => face::view(app),
            Page::Avatars => avatars::view(app),
            Page::Deck => deck::view(app),
            Page::Room => room::view(app),
            Page::Rewards => rewards::view(app),
            Page::Effects => effects::view(app),
            Page::Guide => guide::view(app),
            Page::Settings => settings::view(app),
        },
    };
    page.push(body).into()
}

fn offline<'a>(error: &ApiError, app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    widgets::card(
        column![
            widgets::heading(t!("server-offline")),
            widgets::body(t!(
                "server-offline-hint",
                address = app.client.base().to_owned()
            )),
            widgets::muted(error_text(error), c),
            widgets::primary(t!("server-retry"), Some(Message::Refresh), c),
        ]
        .spacing(size::M),
        c,
    )
}
