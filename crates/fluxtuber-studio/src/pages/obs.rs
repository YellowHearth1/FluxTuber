//! OBS page: copy the overlay link and put it in a browser source.

use iced::Element;
use iced::widget::{checkbox, column, slider, text_input};

use crate::app::{App, Message};
use crate::i18n::t;
use crate::prefs::{Align, Fade, Gif, Mode, ObsOptions, RoomShown};
use crate::theme::size;
use crate::widgets::{self, Tone};

/// How loud effect sounds are on this overlay, and where OBS lets them through.
fn volume<'a>(options: ObsOptions, c: crate::theme::Colors) -> Element<'a, Message> {
    let pct = options.volume_pct.unwrap_or(100).min(100);
    column![
        widgets::muted(t!("obs-volume", pct = pct), c),
        slider(0..=100_u8, pct, move |v| Message::ObsOptions(ObsOptions {
            volume_pct: (v < 100).then_some(v),
            ..options
        }))
        .step(5_u8),
        widgets::muted(t!("obs-sound-hint"), c),
    ]
    .spacing(size::XS)
    .into()
}

fn align_name(align: Align) -> String {
    match align {
        Align::Left => t!("obs-align-left"),
        Align::Centre => t!("obs-align-centre"),
        Align::Right => t!("obs-align-right"),
    }
}

fn gif_name(gif: Gif) -> String {
    match gif {
        Gif::Loop => t!("obs-gif-loop"),
        Gif::Restart => t!("obs-gif-restart"),
        Gif::Once => t!("obs-gif-once"),
    }
}

fn room_name(room: RoomShown) -> String {
    match room {
        RoomShown::All => t!("obs-room-all"),
        RoomShown::Local => t!("obs-room-local"),
        RoomShown::Linked => t!("obs-room-linked"),
    }
}

fn fade_name(fade: Fade) -> String {
    match fade {
        Fade::Off => t!("obs-fade-off"),
        Fade::Quick => t!("obs-fade-quick"),
        Fade::Soft => t!("obs-fade-soft"),
        Fade::Slow => t!("obs-fade-slow"),
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    let options = app.prefs.obs;
    let link = app.client.obs_url(&data.fluxer.voice_key, options);
    let listening = data.fluxer.listening;
    let mut copy = column![
        widgets::muted(t!("obs-secret"), c),
        checkbox(options.everyone)
            .label(t!("obs-everyone"))
            .on_toggle(move |everyone| Message::ObsOptions(ObsOptions {
                everyone,
                ..options
            })),
        checkbox(options.marks)
            .label(t!("obs-marks"))
            .on_toggle(move |marks| Message::ObsOptions(ObsOptions { marks, ..options })),
        checkbox(!options.no_pictures)
            .label(t!("obs-pictures"))
            .on_toggle(move |on| Message::ObsOptions(ObsOptions {
                no_pictures: !on,
                ..options
            })),
        checkbox(options.labels)
            .label(t!("obs-labels"))
            .on_toggle(move |labels| Message::ObsOptions(ObsOptions { labels, ..options })),
        checkbox(!options.no_sound)
            .label(t!("obs-sound"))
            .on_toggle(move |on| Message::ObsOptions(ObsOptions {
                no_sound: !on,
                ..options
            })),
    ]
    .push((!options.no_sound).then(|| volume(options, c)))
    .push(widgets::choose(
        t!("obs-align"),
        widgets::picks(&Align::ALL, align_name),
        options.align,
        move |align| Message::ObsOptions(ObsOptions { align, ..options }),
    ))
    .push((!data.collab.links.is_empty()).then(|| {
        widgets::choose(
            t!("obs-room"),
            widgets::picks(&RoomShown::ALL, room_name),
            options.room,
            move |room| Message::ObsOptions(ObsOptions { room, ..options }),
        )
    }))
    .push(widgets::choose(
        t!("obs-fade"),
        widgets::picks(&Fade::ALL, fade_name),
        options.fade,
        move |fade| Message::ObsOptions(ObsOptions { fade, ..options }),
    ))
    .push(widgets::choose(
        t!("obs-gif"),
        widgets::picks(&Gif::ALL, gif_name),
        options.gif,
        move |gif| Message::ObsOptions(ObsOptions { gif, ..options }),
    ))
    .push(widgets::primary(t!("obs-copy"), Some(Message::CopyObs), c))
    .spacing(size::S);
    if app.prefs.obs_link_copied {
        copy = copy.push(widgets::muted(t!("obs-after"), c));
    }
    if app.prefs.mode == Mode::Manual {
        // Shown read-only (no on_input) so it can be selected but not edited.
        copy = copy.push(text_input("", &link).padding(size::S).size(size::TEXT_S));
        copy = copy.push(widgets::muted(t!("obs-options"), c));
    }
    let status = if listening {
        widgets::status(t!("obs-listening"), Tone::Good, c)
    } else if app.prefs.way != crate::prefs::Way::Fluxer {
        // Without Fluxer, the overlay needs no bot: it only has to be open.
        if data.overlays > 0 {
            widgets::status(t!("obs-open"), Tone::Good, c)
        } else {
            widgets::status(t!("obs-waiting"), Tone::Wait, c)
        }
    } else if data.fluxer.has_token {
        widgets::status(t!("obs-waiting"), Tone::Wait, c)
    } else {
        widgets::muted(t!("obs-no-bot"), c)
    };
    column![
        widgets::title(t!("obs-title")),
        widgets::muted(
            match app.prefs.way {
                crate::prefs::Way::Fluxer => t!("obs-intro"),
                crate::prefs::Way::Solo => t!("obs-intro-solo"),
                crate::prefs::Way::Room => t!("obs-intro-room"),
            },
            c
        ),
        widgets::step(
            1,
            app.prefs.obs_link_copied,
            t!("obs-step-copy"),
            copy.into(),
            c
        ),
        widgets::step(
            2,
            listening,
            t!("obs-step-add"),
            widgets::body(t!("obs-step-add-hint")),
            c
        ),
        widgets::step(3, listening, t!("obs-step-check"), status, c),
        super::scenes::part(app, data),
        widgets::card(
            column![
                widgets::body(t!("obs-mic-title")),
                widgets::muted(t!("obs-mic-hint"), c),
                widgets::secondary(
                    t!("obs-mic-open"),
                    Some(Message::OpenUrl(format!("{}/mic", app.client.base()))),
                    c
                ),
            ]
            .spacing(size::S),
            c
        ),
    ]
    .spacing(size::M)
    .into()
}
