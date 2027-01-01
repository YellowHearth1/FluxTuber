//! «Мікрофон»: the program listens to the microphone itself, so the avatar talks with no
//! browser page open; or the microphone page in the browser, as before.

use iced::widget::{checkbox, column, progress_bar, row, slider};
use iced::{Alignment, Element, Length};

use crate::api::{LocalMicSettings, LocalMicView};
use crate::app::{App, LocalMicMsg, Message};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets::{self, Pick, Tone};

fn msg(m: LocalMicMsg) -> Message {
    Message::LocalMic(m)
}

/// Whom the microphone speaks for: everyone on the list.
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

/// Which microphone: the system's default first.
fn devices(view: &LocalMicView) -> Vec<Pick<Option<String>>> {
    let mut list = vec![Pick {
        value: None,
        label: t!("mic-device-default"),
    }];
    list.extend(view.devices.iter().map(|d| Pick {
        value: Some(d.id.clone()),
        label: widgets::short(&d.name, 60),
    }));
    list
}

fn status<'a>(view: &LocalMicView, c: Colors) -> Option<Element<'a, Message>> {
    let s = &view.status;
    if s.listening {
        let name = s.device_name.clone().unwrap_or_default();
        Some(widgets::status(
            t!("mic-listening", device = name),
            Tone::Good,
            c,
        ))
    } else {
        s.error
            .clone()
            .map(|e| widgets::status(t!("mic-error", detail = e), Tone::Bad, c))
    }
}

fn program<'a>(app: &App, view: &LocalMicView, c: Colors) -> Element<'a, Message> {
    if !view.available {
        return widgets::card(
            column![
                widgets::heading(t!("mic-program")),
                widgets::status(t!("mic-not-built"), Tone::Quiet, c),
            ]
            .spacing(size::S),
            c,
        );
    }
    let s = app.local_mic_settings();
    let has_person = s.person.is_some();
    let on = checkbox(s.enabled).label(t!("mic-enabled"));
    let on = if has_person {
        let s2 = s.clone();
        on.on_toggle(move |enabled| {
            msg(LocalMicMsg::Set(LocalMicSettings {
                enabled,
                ..s2.clone()
            }))
        })
    } else {
        on
    };
    let (s_person, s_device, s_threshold, s_hold, s_ptt) =
        (s.clone(), s.clone(), s.clone(), s.clone(), s.clone());
    let release = msg(LocalMicMsg::SlideEnd);
    let threshold_pct = (s.threshold * 100.0).round() as u32;
    let mut part = column![
        widgets::heading(t!("mic-program")),
        widgets::muted(t!("mic-program-hint"), c),
        widgets::choose(
            t!("mic-person"),
            people(app),
            s.person.clone(),
            move |person| {
                msg(LocalMicMsg::Set(LocalMicSettings {
                    person,
                    ..s_person.clone()
                }))
            }
        ),
        widgets::choose(
            t!("mic-device"),
            devices(view),
            s.device.clone(),
            move |device| {
                msg(LocalMicMsg::Set(LocalMicSettings {
                    device,
                    ..s_device.clone()
                }))
            }
        ),
        on,
    ]
    .spacing(size::S);
    if !has_person {
        part = part.push(widgets::muted(t!("mic-pick-person"), c));
    }
    part = part
        .push(status(view, c))
        .push(widgets::muted(t!("mic-level"), c))
        .push(
            progress_bar(0.0..=1.0, view.level)
                .girth(10)
                .length(Length::Fill),
        )
        .push(widgets::muted(t!("mic-threshold", pct = threshold_pct), c))
        .push(
            slider(0.0..=1.0, s.threshold, move |v| {
                msg(LocalMicMsg::Slide(LocalMicSettings {
                    threshold: v,
                    ..s_threshold.clone()
                }))
            })
            .step(0.01)
            .on_release(release.clone()),
        )
        .push(quiet(view, c));
    // The rest is fine-tuning: «Просто» keeps the page to what starts the avatar talking.
    if app.prefs.mode == crate::prefs::Mode::Simple {
        return widgets::card(part, c);
    }
    part = part
        .push(widgets::muted(t!("mic-hold", ms = s.hold_ms), c))
        .push(
            slider(100.0..=1500.0, f64::from(s.hold_ms), move |v| {
                msg(LocalMicMsg::Slide(LocalMicSettings {
                    hold_ms: v as u32,
                    ..s_hold.clone()
                }))
            })
            .step(50.0)
            .on_release(release),
        )
        .push(
            checkbox(s.push_to_talk)
                .label(t!("mic-ptt"))
                .on_toggle(move |push_to_talk| {
                    msg(LocalMicMsg::Set(LocalMicSettings {
                        push_to_talk,
                        ..s_ptt.clone()
                    }))
                }),
        )
        .push(widgets::muted(t!("mic-ptt-hint"), c))
        .push(vowels(view, c));
    widgets::card(part, c)
}

/// Measuring the quiet: say nothing for a few seconds, and the threshold goes a little above
/// the room's own sound.
fn quiet<'a>(view: &LocalMicView, c: Colors) -> Element<'a, Message> {
    let q = &view.quiet;
    let press = (view.status.listening && !q.measuring).then_some(msg(LocalMicMsg::MeasureQuiet));
    let line = if q.measuring {
        Some((t!("mic-quiet-listening"), Tone::Wait))
    } else {
        q.last.map(|last| {
            let pct = (last.threshold * 100.0).round() as u32;
            (t!("mic-quiet-done", pct = pct), Tone::Good)
        })
    };
    column![
        row![
            widgets::secondary(t!("mic-quiet"), press, c),
            widgets::muted(t!("mic-quiet-hint"), c),
        ]
        .spacing(size::S)
        .align_y(Alignment::Center)
    ]
    .push(line.map(|(text, tone)| widgets::status(text, tone, c)))
    .spacing(size::S)
    .into()
}

/// The streamer's own vowels: press one, say it long, and the program keeps how you say it.
fn vowels<'a>(view: &LocalMicView, c: Colors) -> Element<'a, Message> {
    use fluxtuber_format::Vowel;
    let v = &view.vowels;
    let letter = crate::pages::arrange::vowel_letter;
    let listening = view.status.listening;
    let mut buttons = Vec::new();
    for vowel in Vowel::ALL {
        let label = if v.stored.contains(&vowel) {
            t!("mic-vowel-done", vowel = letter(vowel))
        } else {
            letter(vowel)
        };
        let press =
            (listening && v.storing.is_none()).then_some(msg(LocalMicMsg::StoreVowel(vowel)));
        buttons.push(widgets::secondary(label, press, c));
    }
    if !v.stored.is_empty() {
        buttons.push(widgets::secondary(
            t!("mic-vowels-reset"),
            Some(msg(LocalMicMsg::ClearVowels)),
            c,
        ));
    }
    let line = match (v.storing, v.last) {
        (Some(vowel), _) => Some((t!("mic-vowel-say", vowel = letter(vowel)), Tone::Wait)),
        (None, Some(last)) if last.ok => Some((
            t!("mic-vowel-stored", vowel = letter(last.vowel)),
            Tone::Good,
        )),
        (None, Some(_)) => Some((t!("mic-vowel-no-voice"), Tone::Bad)),
        (None, None) => None,
    };
    column![
        widgets::muted(t!("mic-vowels"), c),
        widgets::actions(buttons),
    ]
    .push(line.map(|(text, tone)| widgets::status(text, tone, c)))
    .push(widgets::muted(t!("mic-vowels-hint"), c))
    .spacing(size::S)
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let c = app.colors();
    let Some(data) = &app.data else {
        return widgets::status(t!("loading"), Tone::Wait, c);
    };
    column![
        widgets::title(t!("mic-title")),
        widgets::muted(t!("mic-intro"), c),
        program(app, &data.local_mic, c),
        widgets::card(
            column![
                widgets::heading(t!("mic-browser")),
                widgets::muted(t!("mic-browser-hint"), c),
                widgets::secondary(
                    t!("mic-browser-open"),
                    Some(Message::OpenUrl(format!("{}/mic", app.client.base()))),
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
