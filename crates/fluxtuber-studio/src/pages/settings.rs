//! Settings page: language, colours, start at login, and (by hand) the server address.

use iced::Element;
use iced::widget::{column, toggler};

use crate::app::{App, Message, SettingsMsg};
use crate::i18n::{self, t};
use crate::prefs::{Mode, ThemeChoice};
use crate::theme::size;
use crate::widgets::{self, Kind};

fn msg(m: SettingsMsg) -> Message {
    Message::Settings(m)
}

fn choice<'a>(label: String, on: bool, m: SettingsMsg, app: &'a App) -> Element<'a, Message> {
    widgets::button_with(
        label,
        Some(msg(m)),
        Kind::Menu { selected: on },
        app.colors(),
    )
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let lang = i18n::current();
    let mut page = column![
        widgets::title(t!("settings-title")),
        widgets::card(
            column![
                widgets::heading(t!("settings-language")),
                widgets::actions(vec![
                    choice(
                        "Українська".into(),
                        lang == "uk",
                        SettingsMsg::Language("uk"),
                        app
                    ),
                    choice(
                        "English".into(),
                        lang == "en",
                        SettingsMsg::Language("en"),
                        app
                    ),
                ]),
            ]
            .spacing(size::S),
            c,
        ),
        widgets::card(
            column![
                widgets::heading(t!("settings-theme")),
                widgets::actions(vec![
                    choice(
                        t!("theme-dark"),
                        app.prefs.theme == ThemeChoice::Dark,
                        SettingsMsg::Theme(ThemeChoice::Dark),
                        app,
                    ),
                    choice(
                        t!("theme-light"),
                        app.prefs.theme == ThemeChoice::Light,
                        SettingsMsg::Theme(ThemeChoice::Light),
                        app,
                    ),
                ]),
            ]
            .spacing(size::S),
            c,
        ),
    ]
    .spacing(size::M);
    if let Some(data) = app.data.as_ref().filter(|d| d.autostart.available) {
        let on = data.autostart.status.is_some_and(|s| s.on);
        page = page.push(widgets::card(
            column![
                toggler(on)
                    .label(t!("settings-autostart"))
                    .on_toggle(|v| msg(SettingsMsg::Autostart(v))),
                widgets::muted(t!("settings-autostart-hint"), c),
            ]
            .spacing(size::S),
            c,
        ));
    }
    page = page.push(widgets::card(
        column![
            widgets::heading(t!("backup-heading")),
            widgets::muted(t!("backup-hint"), c),
            widgets::secondary(t!("backup-button"), Some(msg(SettingsMsg::SaveBackup)), c),
        ]
        .spacing(size::S),
        c,
    ));
    page = page.push(super::checkup::card(app));
    if app.prefs.mode == Mode::Manual {
        page = page.push(widgets::card(
            column![
                widgets::field(
                    t!("settings-server"),
                    &app.settings.server,
                    |v| msg(SettingsMsg::Server(v)),
                    Some(msg(SettingsMsg::SaveServer)),
                    false,
                ),
                widgets::muted(t!("settings-server-hint"), c),
                widgets::secondary(t!("save"), Some(msg(SettingsMsg::SaveServer)), c),
            ]
            .spacing(size::S),
            c,
        ));
    }
    page.into()
}
