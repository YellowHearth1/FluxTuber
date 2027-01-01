//! «Пульт»: a tile for each thing the streamer switches by hand, lit while it is on, with the
//! key combination under it. A press on «Клавіші» waits for the next combination.

use iced::widget::{checkbox, column, container, mouse_area, row, text};
use iced::{Alignment, Background, Border, Element, Length};

use crate::app::{App, DeckMsg, Message};
use crate::deck::{self, Action, Tile};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Kind, Pick, Tone};

/// Width of one tile; a row holds as many as fit.
const TILE_WIDTH: f32 = 190.0;

fn msg(m: DeckMsg) -> Message {
    Message::Deck(m)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let mut page = column![
        widgets::title(t!("page-deck")),
        widgets::muted(t!("deck-hint"), c),
    ]
    .spacing(size::M)
    .width(Length::Fill);
    let Some(data) = app.data.as_ref() else {
        return page.into();
    };
    let Some(person) = app.deck_person() else {
        let add_me = Some(Message::Roster(crate::app::RosterMsg::AddMe));
        return page
            .push(widgets::muted(t!("deck-no-people"), c))
            .push(widgets::primary(t!("roster-add-me"), add_me, c))
            .into();
    };
    if data.participants.len() > 1 {
        let people: Vec<Pick<String>> = data
            .participants
            .iter()
            .map(|p| Pick {
                value: p.fluxer_user_id.clone(),
                label: widgets::short(&p.display_name, widgets::NAME_CHARS),
            })
            .collect();
        page = page.push(widgets::choose(
            t!("deck-person"),
            people,
            person.clone(),
            |id| msg(DeckMsg::Person(id)),
        ));
    }
    page = page.push(line(app, c));
    let wardrobe = data
        .participants
        .iter()
        .find(|p| p.fluxer_user_id == person)
        .is_some_and(|p| !p.wardrobe.is_empty());
    let avatar = app.deck_avatar();
    let tiles = deck::tiles(
        avatar.as_ref(),
        wardrobe,
        &data.rewards.effects,
        crate::i18n::current(),
    );
    let grid = row(tiles.into_iter().map(|tile| one(app, &person, tile, c)))
        .spacing(size::M)
        .wrap()
        .vertical_spacing(size::M);
    let mut page = page.push(grid);
    if avatar.as_ref().is_some_and(|a| !a.expressions.is_empty()) {
        page = page.push(
            column![
                widgets::secondary(
                    t!("deck-number-keys"),
                    Some(msg(DeckMsg::NumberKeys(person.clone()))),
                    c
                ),
                widgets::muted(t!("deck-number-keys-hint"), c),
            ]
            .spacing(size::S),
        );
    }
    if crate::global_keys::available() {
        page = page.push(
            checkbox(app.prefs.keys_everywhere)
                .label(t!("deck-everywhere"))
                .on_toggle(|on| msg(DeckMsg::Everywhere(on))),
        );
    }
    if portal_offered() {
        page = page.push(
            checkbox(app.prefs.keys_portal)
                .label(t!("deck-portal"))
                .on_toggle(|on| msg(DeckMsg::Portal(on))),
        );
    }
    page = page.push(
        checkbox(app.prefs.controllers)
            .label(t!("deck-controllers"))
            .on_toggle(|on| msg(DeckMsg::Controllers(on))),
    );
    if app.prefs.controllers {
        page = page.push(widgets::muted(t!("deck-controllers-on"), c));
    }
    page.into()
}

/// Wayland with a session bus: the desktop's portal may give the combinations.
fn portal_offered() -> bool {
    !crate::global_keys::available() && crate::portal_keys::available()
}

/// Where the combinations work on this desktop.
fn where_keys_work(app: &App) -> String {
    if portal_offered() && app.prefs.keys_portal {
        t!("deck-portal-on")
    } else if portal_offered() {
        t!("deck-wayland-portal")
    } else if !crate::global_keys::available() {
        t!("deck-wayland")
    } else if app.prefs.keys_everywhere {
        t!("deck-everywhere-on")
    } else {
        t!("deck-window-only")
    }
}

/// One line over the tiles that is always there, so the tiles never move: the tile waiting
/// for its keys, what the last new combination did, or where the combinations work.
fn line(app: &App, c: Colors) -> Element<'_, Message> {
    let (words, cancel) = match (&app.deck.listening, &app.deck.said) {
        (Some((_, action)), _) => (
            widgets::status(
                if app.prefs.controllers {
                    t!("deck-listening-controllers", tile = app.tile_name(action))
                } else {
                    t!("deck-listening", tile = app.tile_name(action))
                },
                Tone::Wait,
                c,
            ),
            Some(widgets::secondary(
                t!("deck-cancel"),
                Some(msg(DeckMsg::Cancel)),
                c,
            )),
        ),
        (None, Some((said, tone))) => (widgets::status(said.clone(), *tone, c), None),
        (None, None) => (widgets::muted(where_keys_work(app), c), None),
    };
    let mut line = row![container(words).width(Length::Fill)]
        .spacing(size::M)
        .align_y(Alignment::Center);
    if let Some(cancel) = cancel {
        line = line.push(cancel);
    }
    widgets::card(line, c)
}

/// Whether a tile's look is on now: the expression worn, or a toggle switched on.
fn lit(app: &App, person: &str, action: &Action) -> bool {
    let worn = || {
        app.data
            .as_ref()
            .and_then(|d| d.moods.get(person))
            .and_then(|m| m.expression.clone())
    };
    match action {
        Action::AsDrawn => worn().is_none(),
        Action::Expression(name) => worn().as_deref() == Some(name.as_str()),
        Action::Toggle(name) => app.toggle_on(person, name),
        Action::MicHold => app.deck.held.iter().any(|p| p == person),
        _ => false,
    }
}

fn one<'a>(app: &'a App, person: &str, tile: Tile, c: Colors) -> Element<'a, Message> {
    let label = widgets::short(&app.tile_name(&tile.action), 40);
    let on = lit(app, person, &tile.action);
    let top: Element<'a, Message> = if tile.action == Action::MicHold {
        hold_tile(label, person, on, c)
    } else {
        let kind = if on { Kind::Primary } else { Kind::Secondary };
        widgets::wide(
            label,
            Some(msg(DeckMsg::Run(person.to_owned(), tile.action.clone()))),
            kind,
            c,
        )
    };
    let keys = app.prefs.keys.of(person, &tile.action).map(|k| k.label());
    let under: Element<'a, Message> = match keys {
        Some(keys) => row![
            container(widgets::muted(keys, c)).width(Length::Fill),
            widgets::secondary(
                t!("deck-forget"),
                Some(msg(DeckMsg::Forget(person.to_owned(), tile.action.clone()))),
                c,
            ),
        ]
        .spacing(size::S)
        .align_y(Alignment::Center)
        .into(),
        None => widgets::secondary(
            t!("deck-keys"),
            Some(msg(DeckMsg::Listen(person.to_owned(), tile.action.clone()))),
            c,
        ),
    };
    // Where the program hears no keys outside its window, the desktop's own hotkeys run the
    // tile's command instead.
    let under: Element<'a, Message> = if crate::global_keys::available() {
        under
    } else {
        column![
            under,
            widgets::secondary(
                t!("deck-command"),
                Some(msg(DeckMsg::Copy(person.to_owned(), tile.action))),
                c,
            ),
        ]
        .spacing(size::XS)
        .into()
    };
    container(column![top, under].spacing(size::S))
        .width(TILE_WIDTH)
        .padding(size::S)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.surface)),
            border: Border {
                color: c.border,
                width: 1.0,
                radius: size::RADIUS.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// Push-to-talk talks while the tile is held, so it is not a button: a button acts when it is
/// let go. Leaving the tile with the mouse held lets go too.
fn hold_tile<'a>(label: String, person: &str, on: bool, c: Colors) -> Element<'a, Message> {
    let (bg, fg) = if on {
        (c.accent, c.on_accent)
    } else {
        (c.surface_alt, c.text)
    };
    let face = container(
        text(label)
            .size(size::TEXT)
            .color(fg)
            .center()
            .width(Length::Fill),
    )
    .padding([size::S, size::M])
    .center_x(Length::Fill)
    .style(move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: size::RADIUS.into(),
        },
        ..container::Style::default()
    });
    let (down, up, gone) = (person.to_owned(), person.to_owned(), person.to_owned());
    mouse_area(face)
        .on_press(msg(DeckMsg::Hold(down, true)))
        .on_release(msg(DeckMsg::Hold(up, false)))
        .on_exit(msg(DeckMsg::Hold(gone, false)))
        .into()
}
