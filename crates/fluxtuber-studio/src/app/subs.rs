//! Background work of the window: the server's event socket, clocks for pages that move, and
//! keys and dropped files.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use iced::Subscription;

use super::*;

impl App {
    /// Background work: the server's event socket, a slow poll while a page shows the bot, and
    /// dropped files.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![iced::event::listen_with(
            |event, status, _window| match event {
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::FileDropped(path))
                }
                // Only when no widget took it: an open list or a typing field closes first.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                }) if status == iced::event::Status::Ignored => Some(Message::Escape),
                // Ctrl+Z and Ctrl+Shift+Z by the key's place, so they work in any layout.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    physical_key:
                        iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::KeyZ),
                    modifiers,
                    ..
                }) if modifiers.command() => Some(Message::History(modifiers.shift())),
                // The pult's key combinations, only when no field is typing.
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    physical_key,
                    modifiers,
                    repeat,
                    ..
                }) if status == iced::event::Status::Ignored => Some(Message::Deck(
                    DeckMsg::KeyDown(physical_key, modifiers, repeat),
                )),
                iced::Event::Keyboard(iced::keyboard::Event::KeyReleased {
                    physical_key, ..
                }) => Some(Message::Deck(DeckMsg::KeyUp(physical_key))),
                _ => None,
            },
        )];
        // The pult's combinations while another window is in front, on X11 and Windows. Waiting for a new
        // combination lets every grab go, so the window hears the keys being pressed.
        if self.prefs.keys_everywhere
            && self.deck.listening.is_none()
            && crate::global_keys::available()
        {
            let combos: Vec<crate::deck::Combo> = self
                .prefs
                .keys
                .0
                .iter()
                .map(|b| b.combo.clone())
                .filter(crate::global_keys::goes_far)
                .collect();
            #[cfg(windows)]
            let listen = crate::win_keys::listen;
            #[cfg(not(windows))]
            let listen = crate::global_keys::listen;
            #[cfg(windows)]
            if combos.is_empty() {
                crate::win_keys::sync(&[]);
            }
            if !combos.is_empty() {
                subs.push(
                    Subscription::run_with(combos, listen)
                        .map(|h| Message::Deck(DeckMsg::Heard(h))),
                );
            }
        } else {
            // Windows keeps a registered combination from every other program until it is let
            // go, so it is let go as soon as the window no longer listens.
            #[cfg(windows)]
            crate::win_keys::sync(&[]);
        }
        // Gamepads and MIDI controllers, on any desktop, also while a tile waits for its input.
        if self.prefs.controllers {
            subs.push(
                Subscription::run_with((), crate::controllers::listen)
                    .map(|h| Message::Deck(DeckMsg::Controller(h))),
            );
        }
        // The same on Wayland, through the desktop's portal, once the streamer switched it on.
        if self.prefs.keys_portal
            && self.deck.listening.is_none()
            && !crate::global_keys::available()
            && crate::portal_keys::available()
        {
            let wanted = self.portal_wanted();
            if !wanted.is_empty() {
                subs.push(
                    Subscription::run_with(wanted, crate::portal_keys::listen)
                        .map(|h| Message::Deck(DeckMsg::Heard(h))),
                );
            }
        }
        // The live preview asks for the clock only as often as its picture can change.
        if let Some(a) = self
            .arrange
            .as_ref()
            .filter(|a| a.preview && self.page == Page::Avatars)
        {
            subs.push(
                iced::time::every(a.preview_tick())
                    .map(|now: Instant| Message::Arrange(ArrangeMsg::Tick(now))),
            );
            // Hearing the voice, it asks the microphone how loud it is ten times a second.
            if a.ear.on && self.conn == Conn::Online {
                subs.push(
                    iced::time::every(Duration::from_millis(super::HEAR_EVERY_MS))
                        .map(|_: Instant| Message::Arrange(ArrangeMsg::HearTick)),
                );
            }
        }
        if self.conn == Conn::Online {
            subs.push(Subscription::run_with(
                self.client.events_url(),
                server_events,
            ));
            // The «Камера» page says how long ago the last face came.
            if self.page == Page::Face {
                subs.push(
                    iced::time::every(Duration::from_secs(1))
                        .map(|_: Instant| Message::Face(FaceMsg::Tick)),
                );
            }
            // The loudness bar on the «Мікрофон» page moves about seven times a second.
            if self.page == Page::Mic {
                subs.push(
                    iced::time::every(Duration::from_millis(150))
                        .map(|_: Instant| Message::LocalMic(LocalMicMsg::Tick)),
                );
            }
            // While this program is in a friend's room, the Room page looks every 2 seconds.
            if self.page == Page::Room && self.join_live() {
                subs.push(
                    iced::time::every(Duration::from_secs(2))
                        .map(|_: Instant| Message::Join(JoinMsg::Tick)),
                );
            }
            if self.page == Page::Room && self.collab_live() {
                subs.push(
                    iced::time::every(Duration::from_secs(3))
                        .map(|_: Instant| Message::Collab(CollabMsg::Tick)),
                );
            }
            // The Rewards page also shows recent rewards, which arrive without an event when
            // nothing plays, so it is read again while it is open.
            if matches!(
                self.page,
                Page::Start | Page::Voice | Page::Obs | Page::Rewards | Page::Effects
            ) {
                subs.push(iced::time::every(POLL).map(|_: Instant| Message::Refresh));
            }
        }
        Subscription::batch(subs)
    }
}

/// How often events that come many times a second (talking, loudness, the camera) may make
/// the window read everything again. Each read redraws the whole window, which costs a few
/// percent of a processor when it happens twice a second; the window shows none of these
/// live (the «Мікрофон» page reads its loudness bar by itself), so every 3 seconds is plenty.
const LIVE_EVERY: Duration = Duration::from_secs(3);

/// Events that change many times a second and that the window shows only as a side note.
fn is_live(event: &str) -> bool {
    let kind = serde_json::from_str::<serde_json::Value>(event)
        .ok()
        .and_then(|v| v.get("t").and_then(|t| t.as_str()).map(str::to_owned));
    matches!(
        kind.as_deref(),
        Some("speaking" | "level" | "vowel" | "face" | "look")
    )
}

/// The server's event socket. An event means "read again": at once for most, at most once a
/// [`LIVE_EVERY`] for live ones, and always once more after the last of them, so the window
/// ends up right. The socket reconnects by itself.
#[expect(
    clippy::ptr_arg,
    reason = "Subscription::run_with hands the data over as &String"
)]
fn server_events(url: &String) -> impl futures_util::Stream<Item = Message> + use<> {
    let url = url.clone();
    iced::stream::channel(8, async move |mut out| {
        loop {
            if let Ok((mut socket, _)) = tokio_tungstenite::connect_async(url.as_str()).await {
                let mut last: Option<Instant> = None;
                let mut waiting = false;
                loop {
                    let next = if waiting {
                        let at = last.map_or_else(Instant::now, |l| l + LIVE_EVERY);
                        match tokio::time::timeout_at(at.into(), socket.next()).await {
                            Ok(next) => next,
                            Err(_) => {
                                waiting = false;
                                last = Some(Instant::now());
                                if out.send(Message::ServerEvent).await.is_err() {
                                    return;
                                }
                                continue;
                            }
                        }
                    } else {
                        socket.next().await
                    };
                    let Some(Ok(message)) = next else { break };
                    if !message.is_text() {
                        continue;
                    }
                    let Ok(text) = message.to_text() else {
                        continue;
                    };
                    if is_live(text) && last.is_some_and(|l| l.elapsed() < LIVE_EVERY) {
                        waiting = true;
                        continue;
                    }
                    waiting = false;
                    last = Some(Instant::now());
                    if out.send(Message::ServerEvent).await.is_err() {
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::is_live;

    #[test]
    fn talking_and_loudness_are_live_and_changes_are_not() {
        assert!(is_live(
            r#"{"t":"speaking","fluxer_user_id":"1","speaking":true}"#
        ));
        assert!(is_live(r#"{"t":"level","fluxer_user_id":"1","level":0.5}"#));
        assert!(is_live(r#"{"t":"look","fluxer_user_id":"1","x":0,"y":0}"#));
        assert!(!is_live(r#"{"t":"roster"}"#));
        assert!(!is_live(r#"{"t":"mood","fluxer_user_id":"1"}"#));
        assert!(!is_live("not json"));
    }
}
