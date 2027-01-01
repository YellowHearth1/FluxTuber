//! «Камера»: face tracking. OpenSeeFace beside FluxTuber, or FluxTuber itself with
//! OpenSeeFace's models, watches the camera, also the virtual camera of OBS, and one person's
//! avatar blinks, talks and leans with the face.

use iced::widget::{checkbox, column, slider, text_input};
use iced::{Element, Length};

use crate::api::{FaceSettings, FaceSource, FaceView, LookAt};
use crate::app::{App, FaceMsg, Message};
use crate::i18n::t;
use crate::prefs::Mode;
use crate::theme::{Colors, size};
use crate::widgets::{self, Pick, Tone};

/// How to start OpenSeeFace for FluxTuber; the camera number goes after `-c`.
const TRACKER_COMMAND: &str = "uv run facetracker.py -c 0";

fn look_name(look: LookAt) -> String {
    match look {
        LookAt::Face => t!("face-look-face"),
        LookAt::Mouse => t!("face-look-mouse"),
        LookAt::Gamepad => t!("face-look-gamepad"),
        LookAt::Keys => t!("face-look-keys"),
        LookAt::Eyes => t!("face-look-eyes"),
    }
}

fn source_name(source: FaceSource) -> String {
    match source {
        FaceSource::OpenSeeFace => t!("face-source-openseeface"),
        FaceSource::Camera => t!("face-source-camera"),
    }
}

fn msg(m: FaceMsg) -> Message {
    Message::Face(m)
}

fn people(app: &App) -> Vec<Pick<Option<String>>> {
    app.data
        .as_ref()
        .map(|d| {
            d.participants
                .iter()
                .map(|p| Pick {
                    value: Some(p.fluxer_user_id.clone()),
                    label: widgets::short(&p.display_name, widgets::NAME_CHARS),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn status<'a>(view: &FaceView, enabled: bool, c: Colors) -> Element<'a, Message> {
    let s = &view.status;
    if let Some(error) = &s.error {
        return widgets::status(t!("face-error", detail = error.clone()), Tone::Bad, c);
    }
    if !enabled || !s.listening {
        return widgets::status(t!("face-off"), Tone::Quiet, c);
    }
    let waiting = if view.settings.source == FaceSource::Camera {
        t!("face-waiting-camera")
    } else {
        t!("face-waiting")
    };
    match s.seen_ms_ago {
        Some(ms) if ms < 1500 => widgets::status(t!("face-seen"), Tone::Good, c),
        Some(ms) => {
            let seconds = ms / 1000;
            widgets::status(t!("face-lost", s = seconds), Tone::Wait, c)
        }
        None => widgets::status(waiting, Tone::Wait, c),
    }
}

/// How to start OpenSeeFace beside FluxTuber.
fn openseeface_card<'a>(c: Colors) -> Element<'a, Message> {
    widgets::card(
        column![
            widgets::heading(t!("face-how")),
            widgets::body(t!("face-how-1")),
            widgets::body(t!("face-how-2")),
            widgets::secondary(
                t!("face-copy-command"),
                Some(Message::CopyText(TRACKER_COMMAND.into())),
                c,
            ),
            widgets::muted(t!("face-how-obs"), c),
            widgets::body(t!("face-how-3")),
        ]
        .spacing(size::S),
        c,
    )
}

/// FluxTuber's own tracking: the models and the camera.
fn camera_card<'a>(
    app: &App,
    s: &FaceSettings,
    view: &FaceView,
    c: Colors,
) -> Element<'a, Message> {
    if !view.camera_built_in {
        return widgets::card(widgets::body(t!("face-camera-not-built")), c);
    }
    let models = &view.models;
    let ready = if s.exact {
        models.exact_ready
    } else {
        models.ready
    };
    let mut card = column![
        widgets::heading(t!("face-camera-how")),
        widgets::muted(t!("face-camera-hint"), c),
    ]
    .spacing(size::S);
    card = if ready {
        card.push(widgets::status(t!("face-models-ready"), Tone::Good, c))
    } else if app.face.fetching {
        card.push(widgets::status(t!("face-models-fetching"), Tone::Wait, c))
    } else {
        card.push(widgets::body(t!("face-models-missing")))
            .push(widgets::primary(
                t!("face-models-fetch"),
                Some(msg(FaceMsg::FetchModels(s.exact))),
                c,
            ))
            .push(widgets::muted(
                t!("face-models-by-hand", folder = models.folder.clone()),
                c,
            ))
    };
    let s_exact = s.clone();
    card = card.push(
        checkbox(s.exact)
            .label(t!("face-exact"))
            .on_toggle(move |exact| {
                msg(FaceMsg::Set(FaceSettings {
                    exact,
                    ..s_exact.clone()
                }))
            }),
    );
    let cameras: Vec<Pick<Option<String>>> = app
        .face
        .cameras
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|cam| Pick {
            label: if cam.name.is_empty() {
                cam.path.clone()
            } else {
                widgets::short(
                    &format!("{} ({})", cam.name, cam.path),
                    widgets::NAME_CHARS * 2,
                )
            },
            value: Some(cam.path),
        })
        .collect();
    if cameras.is_empty() {
        card = card.push(widgets::muted(t!("face-no-cameras"), c));
    } else {
        let s_cam = s.clone();
        card = card.push(widgets::choose(
            t!("face-camera"),
            cameras,
            s.camera.clone(),
            move |camera| {
                msg(FaceMsg::Set(FaceSettings {
                    camera,
                    ..s_cam.clone()
                }))
            },
        ));
    }
    card = card
        .push(widgets::secondary(
            t!("face-look-for-cameras"),
            Some(msg(FaceMsg::LookForCameras)),
            c,
        ))
        .push(widgets::muted(t!("face-camera-obs"), c));
    widgets::card(card, c)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let s = app.face_settings();
    let view = app.face.view.clone().unwrap_or_default();
    let set = |f: fn(&mut FaceSettings, bool), s: &FaceSettings| {
        let s = s.clone();
        move |on| {
            let mut next = s.clone();
            f(&mut next, on);
            msg(FaceMsg::Set(next))
        }
    };
    let person = s.person.clone();
    let on = checkbox(s.enabled).label(t!("face-enabled"));
    let on = if person.is_some() {
        on.on_toggle(set(|s, on| s.enabled = on, &s))
    } else {
        on
    };
    let s_person = s.clone();
    let s_slide = s.clone();
    let s_look = s.clone();
    let s_source = s.clone();
    let seen = view.status.seen_ms_ago.is_some_and(|ms| ms < 1500);
    let mut page = column![
        widgets::title(t!("page-face")),
        widgets::muted(t!("face-hint"), c),
        widgets::choose(
            t!("face-source"),
            widgets::picks(&[FaceSource::Camera, FaceSource::OpenSeeFace], source_name),
            s.source,
            move |source| msg(FaceMsg::Set(FaceSettings {
                source,
                ..s_source.clone()
            }))
        ),
        if s.source == FaceSource::Camera {
            camera_card(app, &s, &view, c)
        } else {
            openseeface_card(c)
        },
        widgets::choose(t!("face-person"), people(app), person, move |person| {
            msg(FaceMsg::Set(FaceSettings {
                person,
                ..s_person.clone()
            }))
        }),
        on,
        status(&view, s.enabled, c),
        checkbox(s.eyes)
            .label(t!("face-eyes"))
            .on_toggle(set(|s, on| s.eyes = on, &s)),
        checkbox(s.mouth)
            .label(t!("face-mouth"))
            .on_toggle(set(|s, on| s.mouth = on, &s)),
        checkbox(s.mirror)
            .label(t!("face-mirror"))
            .on_toggle(set(|s, on| s.mirror = on, &s)),
        widgets::muted(
            t!("face-strength", pct = ((s.strength * 100.0).round() as u32)),
            c
        ),
        slider(0.0..=2.0, s.strength, move |v| {
            msg(FaceMsg::Slide(FaceSettings {
                strength: v,
                ..s_slide.clone()
            }))
        })
        .step(0.05_f32)
        .on_release(msg(FaceMsg::SlideEnd)),
        widgets::secondary(t!("face-straight"), seen.then(|| msg(FaceMsg::Straight)), c),
        widgets::muted(t!("face-straight-hint"), c),
        widgets::choose(
            t!("face-look"),
            widgets::picks(
                &[
                    LookAt::Face,
                    LookAt::Eyes,
                    LookAt::Mouse,
                    LookAt::Keys,
                    LookAt::Gamepad,
                ],
                look_name
            ),
            s.look,
            move |look| msg(FaceMsg::Set(FaceSettings {
                look,
                ..s_look.clone()
            }))
        ),
        widgets::muted(t!("face-look-hint"), c),
    ]
    .spacing(size::M)
    .width(Length::Fill);
    if app.prefs.mode == Mode::Manual && s.source == FaceSource::OpenSeeFace {
        let s_port = s.clone();
        page = page.push(widgets::muted(t!("face-port"), c)).push(
            text_input("11573", &s.port.to_string())
                .on_input(move |v| {
                    let port = v.trim().parse().unwrap_or(s_port.port);
                    msg(FaceMsg::Slide(FaceSettings {
                        port,
                        ..s_port.clone()
                    }))
                })
                .on_submit(msg(FaceMsg::SlideEnd))
                .padding(size::S),
        );
    }
    page.into()
}
