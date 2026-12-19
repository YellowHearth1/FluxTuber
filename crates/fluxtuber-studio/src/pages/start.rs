//! Start page: the list of what is set up, ticked by itself, and the next step.

use iced::Element;
use iced::widget::column;

use super::Page;
use crate::app::{App, Conn, Message};
use crate::checklist::{Facts, Item};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::size;
use crate::widgets::{self, Tone};

fn label(item: Item) -> String {
    match item {
        Item::Server => t!("check-server"),
        Item::Roster => t!("check-roster"),
        Item::Token => t!("check-token"),
        Item::Follow => t!("check-follow"),
        Item::InVoice => t!("check-in-voice"),
        Item::Obs => t!("check-obs"),
        Item::Rewards => t!("check-rewards"),
    }
}

fn hint(item: Item) -> String {
    match item {
        Item::Server => t!("check-server-hint"),
        Item::Roster => t!("check-roster-hint"),
        Item::Token => t!("check-token-hint"),
        Item::Follow => t!("check-follow-hint"),
        Item::InVoice => t!("check-in-voice-hint"),
        Item::Obs => t!("check-obs-hint"),
        Item::Rewards => t!("check-rewards-hint"),
    }
}

fn page_for(item: Item) -> Option<Page> {
    match item {
        Item::Server => None,
        Item::Roster => Some(Page::Avatars),
        Item::Token | Item::Follow | Item::InVoice => Some(Page::Voice),
        Item::Obs => Some(Page::Obs),
        Item::Rewards => Some(Page::Rewards),
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let facts = Facts {
        online: app.conn == Conn::Online,
        data: app.data.as_ref(),
        obs_link_copied: app.prefs.obs_link_copied,
    };
    let next = facts.next();
    let simple = app.prefs.mode == Mode::Simple;
    let mut list = column![widgets::title(t!("start-title"))].spacing(size::M);
    list = list.push(if next.is_none() {
        widgets::status(t!("start-all-done"), Tone::Good, c)
    } else {
        widgets::muted(t!("start-intro"), c)
    });
    for (n, item) in Item::ALL.into_iter().enumerate() {
        let done = facts.done(item);
        let mut content = column![].spacing(size::S);
        if simple && !done {
            content = content.push(widgets::muted(hint(item), c));
        }
        if let Some(page) = page_for(item) {
            let go = Some(Message::Go(page));
            content = content.push(if Some(item) == next {
                widgets::primary(t!("start-do"), go, c)
            } else {
                widgets::secondary(t!("start-open"), go, c)
            });
        }
        let mut name = label(item);
        if item.optional() {
            name = format!("{name} {}", t!("optional"));
        }
        list = list.push(widgets::step(n + 1, done, name, content.into(), c));
    }
    if let Some(data) = &app.data {
        list = list.push(widgets::muted(
            t!("version", version = data.version.clone()),
            c,
        ));
    }
    list.into()
}
