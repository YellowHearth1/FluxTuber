//! Avatars page: who is on stream with which avatar, adding avatar files, and removing a
//! picture's background ("Прибрати тло", in `chroma`).

use std::fmt;

use fluxtuber_format::builder::CANVAS_PRESETS;
use iced::widget::{checkbox, column, pick_list, row, slider};
use iced::{Element, Length};

use crate::api::{Avatar, Participant, VoiceFrom};
use crate::app::{
    App, ArrangeMsg, ChromaMsg, CostumesMsg, EditorMsg, Message, PointsMsg, RosterMsg,
};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::{Colors, size};
use crate::widgets::{self, Tone};

/// Avatars with a longer canvas side than this are offered a smaller size.
const SHRINK_FROM: u32 = 1080;

mod costume_choices;
mod moods;
pub(crate) mod wardrobe;

fn msg(m: RosterMsg) -> Message {
    Message::Roster(m)
}

/// An avatar as a choice in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    id: String,
    name: String,
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&widgets::short(&self.name, widgets::NAME_CHARS))
    }
}

fn choices(avatars: &[Avatar]) -> Vec<Choice> {
    avatars
        .iter()
        .map(|a| Choice {
            id: a.id.clone(),
            name: a.name.clone(),
        })
        .collect()
}

fn person<'a>(p: &'a Participant, options: &[Choice], app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let selected = options.iter().find(|o| o.id == p.avatar).cloned();
    let id = p.fluxer_user_id.clone();
    let (toggle_id, remove_id) = (id.clone(), id.clone());
    widgets::card(
        column![
            widgets::heading(widgets::short(&p.display_name, widgets::NAME_CHARS)),
            widgets::muted(
                if p.fluxer_user_id == crate::app::ME {
                    t!("roster-me-line")
                } else {
                    t!("fluxer-id", id = p.fluxer_user_id.clone())
                },
                c
            ),
            row![
                pick_list(options.to_vec(), selected, move |choice: Choice| {
                    msg(RosterMsg::SetAvatar(id.clone(), choice.id))
                })
                .padding(size::S)
                .width(Length::Fill),
                checkbox(p.visible)
                    .label(t!("on-stream"))
                    .on_toggle(move |_| msg(RosterMsg::ToggleVisible(toggle_id.clone()))),
            ]
            .spacing(size::M)
            .align_y(iced::Alignment::Center),
        ]
        .push(
            app.data
                .as_ref()
                .and_then(|d| wardrobe::view(p, &d.avatars, c)),
        )
        .push(voice_from(p, app))
        .push(voice_delay(p, app))
        .push(shared(p, app))
        .push(moods_of(p, app))
        .push(costumes(p, app))
        .push(hotkeys(p, app))
        // On its own line, so it never gets squeezed next to a long name.
        .push(widgets::danger(
            t!("remove"),
            Some(msg(RosterMsg::Remove(remove_id))),
            c,
        ))
        .spacing(size::S),
        c,
    )
}

/// Where the person's talking comes from: shown with every setting, or when it is not the
/// usual choice.
fn voice_from<'a>(p: &Participant, app: &App) -> Option<Element<'a, Message>> {
    if app.prefs.mode != Mode::Manual && p.voice == VoiceFrom::Auto {
        return None;
    }
    let id = p.fluxer_user_id.clone();
    Some(widgets::choose(
        t!("voice-from"),
        widgets::picks(&VoiceFrom::ALL, |v| match v {
            VoiceFrom::Auto => t!("voice-from-auto"),
            VoiceFrom::Mic => t!("voice-from-mic"),
            VoiceFrom::Fluxer => t!("voice-from-fluxer"),
            VoiceFrom::Any => t!("voice-from-any"),
        }),
        p.voice,
        move |v| msg(RosterMsg::Voice(id.clone(), v)),
    ))
}

/// How long the person's own microphone waits, to meet the voice viewers hear through Fluxer:
/// shown with every setting, or when it is set.
fn voice_delay<'a>(p: &Participant, app: &App) -> Option<Element<'a, Message>> {
    let ms = match &app.voice_delay {
        Some((id, ms)) if *id == p.fluxer_user_id => *ms,
        _ => p.voice_delay_ms,
    };
    if (app.prefs.mode != Mode::Manual && ms == 0) || p.voice == VoiceFrom::Fluxer {
        return None;
    }
    let c = app.colors();
    let id = p.fluxer_user_id.clone();
    Some(
        column![
            widgets::muted(t!("voice-delay", ms = ms), c),
            slider(0..=MAX_VOICE_DELAY_MS, ms, move |v| {
                msg(RosterMsg::Delay(id.clone(), v))
            })
            .step(10_u16)
            .on_release(msg(RosterMsg::DelaySave)),
            widgets::muted(t!("voice-delay-hint"), c),
        ]
        .spacing(size::XS)
        .into(),
    )
}

/// The longest voice delay; the server keeps to the same.
const MAX_VOICE_DELAY_MS: u16 = 500;

/// Whether linked rooms show this person: only while there is a collab to show them in.
fn shared<'a>(p: &Participant, app: &App) -> Option<Element<'a, Message>> {
    let collab = &app.data.as_ref()?.collab;
    if collab.links.is_empty() {
        return None;
    }
    let on = collab.shared.contains(&p.fluxer_user_id);
    let id = p.fluxer_user_id.clone();
    Some(
        checkbox(on)
            .label(t!("collab-share"))
            .on_toggle(move |on| Message::Collab(crate::app::CollabMsg::Share(id.clone(), on)))
            .into(),
    )
}

/// Who linked rooms show on this stream now.
fn linked<'a>(app: &App, c: Colors) -> Option<Element<'a, Message>> {
    let people = &app.data.as_ref()?.linked_people;
    if people.is_empty() {
        return None;
    }
    let mut col = column![
        widgets::heading(t!("collab-linked-people")),
        widgets::muted(t!("collab-own-avatar-hint"), c),
    ]
    .spacing(size::S);
    // This server's own avatars, not the ones that came over a link.
    let mut looks = vec![widgets::Pick {
        value: None,
        label: t!("collab-their-avatar"),
    }];
    looks.extend(
        app.data
            .as_ref()
            .map(|d| d.avatars.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|a| !a.id.starts_with("linked-"))
            .map(|a| widgets::Pick {
                value: Some(a.id.clone()),
                label: widgets::short(&a.name, widgets::NAME_CHARS),
            }),
    );
    for p in people {
        let (key, person) = (p.link.clone(), p.person.clone());
        let (own_key, own_person) = (p.link.clone(), p.person.clone());
        col = col.push(
            row![
                widgets::body(t!(
                    "collab-linked-person",
                    name = widgets::short(&p.display_name, widgets::NAME_CHARS),
                    room = widgets::short(&p.via, widgets::NAME_CHARS)
                )),
                iced::widget::Space::new().width(Length::Fill),
                checkbox(p.visible)
                    .label(t!("on-stream"))
                    .on_toggle(move |on| Message::Collab(crate::app::CollabMsg::Show(
                        key.clone(),
                        person.clone(),
                        on
                    ))),
            ]
            .spacing(size::S)
            .align_y(iced::Alignment::Center),
        );
        col = col.push(widgets::choose(
            t!("collab-own-avatar"),
            looks.clone(),
            p.own_avatar.clone(),
            move |avatar| {
                Message::Collab(crate::app::CollabMsg::OwnAvatar(
                    own_key.clone(),
                    own_person.clone(),
                    avatar,
                ))
            },
        ));
    }
    Some(widgets::card(col, c))
}

/// Ready commands for a hotkey program or a Stream Deck: the avatar's expressions and toggles,
/// the next avatar, and the microphone page's switch and push-to-talk.
fn hotkeys<'a>(p: &Participant, app: &'a App) -> Element<'a, Message> {
    let avatar = app
        .data
        .as_ref()
        .and_then(|d| d.avatars.iter().find(|a| a.id == p.avatar));
    let commands = crate::api::mood_commands(
        app.client.base(),
        &p.fluxer_user_id,
        avatar.map_or(&[][..], |a| a.expressions.as_slice()),
        avatar.map_or(&[][..], |a| a.toggles.as_slice()),
        !p.wardrobe.is_empty(),
        &crate::api::CommandNames {
            as_drawn: &t!("moods-as-drawn"),
            next_expression: &t!("moods-next-expression"),
            next_in_group: &t!("moods-next-in-group"),
            next_avatar: &t!("wardrobe-next"),
            mic_flip: &t!("hotkeys-mic-flip"),
            mic_hold: &t!("hotkeys-mic-hold"),
            mic_release: &t!("hotkeys-mic-release"),
        },
    );
    widgets::secondary(
        t!("moods-copy-commands"),
        Some(Message::CopyText(commands)),
        app.colors(),
    )
}

/// The avatar's expression and toggles, when it has any.
fn moods_of<'a>(p: &Participant, app: &'a App) -> Option<Element<'a, Message>> {
    let data = app.data.as_ref()?;
    let avatar = data.avatars.iter().find(|a| a.id == p.avatar)?;
    let mood = data
        .moods
        .get(&p.fluxer_user_id)
        .cloned()
        .unwrap_or_default();
    moods::view(p, avatar, &mood, app.colors())
}

/// What the person wears for costume effects: shown in «Вручну», or once a choice is made.
fn costumes<'a>(p: &Participant, app: &'a App) -> Option<Element<'a, Message>> {
    let data = app.data.as_ref()?;
    let rewards = &data.rewards;
    if app.prefs.mode != Mode::Manual && !costume_choices::has_choices(rewards, &p.fluxer_user_id) {
        return None;
    }
    let own = data
        .avatars
        .iter()
        .find(|a| a.id == p.avatar)
        .map_or(&[][..], |a| a.costumes.as_slice());
    costume_choices::view(p, own, rewards, app.colors())
}

fn add_person(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let ready = !app.roster.new_id.is_empty() && !app.roster.new_name.trim().is_empty();
    let add = ready.then_some(msg(RosterMsg::Add));
    widgets::card(
        column![
            widgets::heading(t!("add-person")),
            widgets::muted(t!("add-person-hint"), c),
            widgets::field(
                t!("add-person-id"),
                &app.roster.new_id,
                |v| msg(RosterMsg::NewId(v)),
                add.clone(),
                false,
            ),
            widgets::field(
                t!("add-person-name"),
                &app.roster.new_name,
                |v| msg(RosterMsg::NewName(v)),
                add.clone(),
                false,
            ),
            widgets::primary(t!("add"), add, c),
        ]
        .spacing(size::S),
        c,
    )
}

fn library<'a>(avatars: &'a [Avatar], app: &'a App) -> Element<'a, Message> {
    let c = app.colors();
    let mut list = column![widgets::heading(t!("library-title"))].spacing(size::S);
    for a in avatars {
        let kind = match a.kind.as_str() {
            "rig" => t!("kind-rig"),
            _ => t!("kind-frames"),
        };
        let mut line = format!("{} · {kind}", widgets::short(&a.name, widgets::NAME_CHARS));
        if a.builtin {
            line = format!("{line} · {}", t!("kind-example"));
        }
        if let Some(canvas) = a.canvas {
            line = format!("{line} · {} × {}", canvas.width, canvas.height);
        }
        if a.chroma_key.is_some() {
            line = format!("{line} · {}", t!("chroma-on"));
        }
        let open = app.chroma.as_ref().filter(|d| d.avatar == a.id);
        let aiming = app.points.as_ref().filter(|p| p.avatar == a.id);
        let dressing = app.costumes.as_ref().filter(|d| d.avatar == a.id);
        let placing = app.arrange.as_deref().filter(|r| r.avatar == a.id);
        let mut buttons = Vec::new();
        // The server keeps an avatar somebody wears; «Повернути» brings a deleted one back.
        let worn = app
            .data
            .as_ref()
            .is_some_and(|s| s.participants.iter().any(|p| p.avatar == a.id));
        // Built-in avatars can not be changed, so they get no buttons.
        if !a.builtin {
            // Only an avatar made of parts has parts to place.
            if a.kind == "rig" {
                let label = if placing.is_some() {
                    t!("arrange-close")
                } else {
                    t!("arrange-button")
                };
                buttons.push(widgets::secondary(
                    label,
                    Some(Message::Arrange(ArrangeMsg::Toggle(a.id.clone()))),
                    c,
                ));
            }
            let label = if aiming.is_some() {
                t!("points-close")
            } else {
                t!("points-button")
            };
            buttons.push(widgets::secondary(
                label,
                Some(Message::Points(PointsMsg::Toggle(a.id.clone()))),
                c,
            ));
            let label = if dressing.is_some() {
                t!("costumes-close")
            } else {
                t!("costumes-button")
            };
            buttons.push(widgets::secondary(
                label,
                Some(Message::Costumes(CostumesMsg::Toggle(a.id.clone()))),
                c,
            ));
            let label = if open.is_some() {
                t!("chroma-close")
            } else {
                t!("chroma-button")
            };
            buttons.push(widgets::secondary(
                label,
                Some(Message::Chroma(ChromaMsg::Toggle(a.id.clone()))),
                c,
            ));
            buttons.push(widgets::danger(
                t!("avatar-delete"),
                (!worn).then(|| Message::DeleteAvatar(a.id.clone())),
                c,
            ));
        }
        // The buttons go under the name: three beside it squeeze a long name.
        let mut entry = column![widgets::body(line)].spacing(size::XS);
        if !buttons.is_empty() {
            entry = entry.push(widgets::actions(buttons));
            if worn {
                entry = entry.push(widgets::muted(t!("avatar-delete-worn"), c));
            }
        }
        if let Some(shrink) = shrink_choice(a) {
            entry = entry.push(shrink);
        }
        list = list.push(entry);
        if let Some(draft) = open {
            list = list.push(super::chroma::view(draft, app));
        }
        if let Some(placing) = placing {
            list = list.push(super::arrange::view(placing, app));
        }
        if let Some(points) = aiming {
            list = list.push(super::points::view(points, app));
        }
        if let Some(costumes) = dressing {
            list = list.push(super::costumes::view(costumes, app));
        }
    }
    let picker = crate::picker::Picker::installed();
    let drop = crate::picker::drop_works();
    let hint = match (drop, picker.is_some()) {
        (true, _) => t!("library-drop"),
        (false, true) => t!("library-choose-hint"),
        (false, false) => t!("library-path-hint"),
    };
    list = list.push(widgets::muted(hint, c));
    let mut buttons = vec![
        widgets::primary(
            t!("library-editor"),
            Some(Message::Editor(EditorMsg::Open)),
            c,
        ),
        widgets::secondary(t!("library-draw"), Some(Message::Go(super::Page::Guide)), c),
    ];
    if picker.is_some() {
        buttons.insert(
            1,
            widgets::secondary(t!("library-choose"), Some(msg(RosterMsg::ChooseFile)), c),
        );
    }
    list = list.push(widgets::actions(buttons));
    // The path field is the way in when nothing else is: no drop and no file window.
    if app.prefs.mode == Mode::Manual || (!drop && picker.is_none()) {
        let ready = !app.roster.path.trim().is_empty();
        list = list.push(widgets::field(
            t!("library-path"),
            &app.roster.path,
            |v| msg(RosterMsg::Path(v)),
            ready.then_some(msg(RosterMsg::ImportPath)),
            false,
        ));
        list = list.push(widgets::secondary(
            t!("library-import"),
            ready.then_some(msg(RosterMsg::ImportPath)),
            c,
        ));
    }
    widgets::card(list, c)
}

pub fn view(app: &App) -> Element<'_, Message> {
    if app.editor.is_some() {
        return super::avatar_editor::view(app);
    }
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    let options = choices(&data.avatars);
    let mut page = column![
        widgets::title(t!("avatars-title")),
        widgets::muted(t!("avatars-intro"), c),
    ]
    .spacing(size::M);
    if data.participants.is_empty() {
        page = page.push(widgets::card(
            column![
                widgets::body(t!("roster-empty")),
                widgets::muted(t!("roster-me-hint"), c),
                widgets::actions(vec![
                    widgets::primary(
                        t!("roster-add-me"),
                        Some(Message::Roster(RosterMsg::AddMe)),
                        c
                    ),
                    widgets::secondary(
                        t!("roster-from-voice"),
                        Some(Message::Go(super::Page::Voice)),
                        c
                    ),
                ]),
            ]
            .spacing(size::S),
            c,
        ));
    }
    for p in &data.participants {
        page = page.push(person(p, &options, app));
    }
    page = page.push(linked(app, c));
    page.push(add_person(app))
        .push(library(&data.avatars, app))
        .into()
}

/// For a big avatar of the streamer's own: a choice of smaller canvas sizes that shrinks it at
/// once. Only avatars bigger than the usual 1080 get it, so the list stays short.
fn shrink_choice<'a>(a: &'a Avatar) -> Option<Element<'a, Message>> {
    let canvas = a.canvas?;
    let longest = canvas.width.max(canvas.height);
    if a.builtin || longest <= SHRINK_FROM {
        return None;
    }
    // Each choice shows the size the avatar will have, which keeps its proportions.
    let picks = CANVAS_PRESETS
        .into_iter()
        .filter(|&side| side < longest)
        .map(|side| {
            let (w, h) = shrunk_size(canvas.width, canvas.height, side);
            widgets::Pick {
                value: side,
                label: format!("{w} × {h}"),
            }
        })
        .collect();
    let id = a.id.clone();
    Some(widgets::choose(t!("shrink-to"), picks, 0, move |side| {
        Message::ShrinkAvatar(id.clone(), side)
    }))
}

/// The canvas after shrinking its longer side to `side`, rounded as the server rounds it.
fn shrunk_size(width: u32, height: u32, side: u32) -> (u32, u32) {
    let factor = side as f32 / width.max(height) as f32;
    let times = |v: u32| ((v as f32 * factor).round() as u32).max(1);
    (times(width), times(height))
}

#[cfg(test)]
mod shrink_tests {
    #[test]
    fn the_shrunk_size_keeps_the_proportions() {
        assert_eq!(super::shrunk_size(4531, 5965, 1080), (820, 1080));
        assert_eq!(super::shrunk_size(3840, 2160, 1080), (1080, 608));
    }
}
