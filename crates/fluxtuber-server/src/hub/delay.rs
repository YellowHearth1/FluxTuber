//! The per-person voice delay (docs/instance-voice/DESIGN.md §3): someone's own microphone
//! usually reaches FluxTuber before their voice reaches the viewers through Fluxer, so the
//! streamer can hold that person's mouth back by up to [`MAX_DELAY_MS`]. Only what the avatar
//! shows waits; what the server knows changes at once.

use std::collections::BTreeMap;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;

use super::{Event, Hub, VoiceFrom};

/// The longest delay a person can have.
pub const MAX_DELAY_MS: u16 = 500;

/// One person's events waiting their turn, in the order they happened.
pub(super) type Line = mpsc::UnboundedSender<(Instant, Event)>;

impl Hub {
    /// Replaces everyone's delay, in milliseconds. People left out have none.
    pub fn set_voice_delays(&self, delays: impl IntoIterator<Item = (String, u16)>) {
        let delays: BTreeMap<String, u16> = delays
            .into_iter()
            .filter(|(_, ms)| *ms > 0)
            .map(|(id, ms)| (id, ms.min(MAX_DELAY_MS)))
            .collect();
        *self.delays.lock().unwrap_or_else(|p| p.into_inner()) = delays;
    }

    /// The delay that applies now: only while the avatar follows the person's own microphone,
    /// since Fluxer voice is what the viewers hear.
    fn delay_now(&self, fluxer_user_id: &str) -> Duration {
        let ms = self
            .delays
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(fluxer_user_id)
            .copied()
            .unwrap_or(0);
        let own = match self.rule(fluxer_user_id) {
            VoiceFrom::Mic => true,
            VoiceFrom::Fluxer => false,
            VoiceFrom::Auto | VoiceFrom::Any => self.has_own_mic(fluxer_user_id),
        };
        if own {
            Duration::from_millis(u64::from(ms))
        } else {
            Duration::ZERO
        }
    }

    /// Tells the overlays about someone's talking, a vowel or a loudness, after their delay.
    /// Once a person has waited, everything of theirs keeps going through the same line, so
    /// nothing overtakes what is still waiting.
    pub(super) fn send_voice(&self, fluxer_user_id: &str, event: Event) {
        let delay = self.delay_now(fluxer_user_id);
        let mut lines = self.lines.lock().unwrap_or_else(|p| p.into_inner());
        let line = match lines.get(fluxer_user_id) {
            Some(line) if !line.is_closed() => Some(line.clone()),
            _ if delay.is_zero() => None,
            // Delays need the server's clock; without it (a test), events go at once.
            _ => tokio::runtime::Handle::try_current().ok().map(|_| {
                let line = start(self.sender.clone());
                lines.insert(fluxer_user_id.to_owned(), line.clone());
                line
            }),
        };
        drop(lines);
        match line {
            Some(line) => {
                let _ = line.send((Instant::now() + delay, event));
            }
            None => {
                let _ = self.sender.send(event);
            }
        }
    }
}

fn start(sender: tokio::sync::broadcast::Sender<Event>) -> Line {
    let (line, mut waiting) = mpsc::unbounded_channel::<(Instant, Event)>();
    tokio::spawn(async move {
        while let Some((at, event)) = waiting.recv().await {
            tokio::time::sleep_until(at).await;
            let _ = sender.send(event);
        }
    });
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Who talks, by the speaking events sent so far.
    fn talking(events: &mut tokio::sync::broadcast::Receiver<Event>) -> Vec<(String, bool)> {
        let mut seen = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Event::Speaking {
                fluxer_user_id,
                speaking,
            } = event
            {
                seen.push((fluxer_user_id, speaking));
            }
        }
        seen
    }

    /// The speaking events of the next `ms` milliseconds, once `count` of them came.
    async fn within(
        events: &mut tokio::sync::broadcast::Receiver<Event>,
        count: usize,
        ms: u64,
    ) -> Vec<(String, bool)> {
        let mut seen = Vec::new();
        for _ in 0..ms / 10 {
            seen.extend(talking(events));
            if seen.len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        seen
    }

    #[tokio::test]
    async fn the_own_microphone_waits_and_keeps_its_order() {
        let hub = Hub::new();
        let mut events = hub.subscribe();
        hub.set_voice_delays([("1".to_owned(), 300), ("2".to_owned(), 300)]);
        hub.own_mic("1", true);
        hub.own_says("1", true);
        assert!(hub.is_speaking("1"), "the server knows at once");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(talking(&mut events), [], "the overlay waits");
        assert_eq!(within(&mut events, 1, 2000).await, [("1".to_owned(), true)]);

        // Fluxer voice is what viewers hear, so it never waits.
        hub.fluxer_says("2", true);
        assert_eq!(talking(&mut events), [("2".to_owned(), true)]);

        // With the delay taken off, what still waits goes first.
        hub.own_says("1", false);
        hub.set_voice_delays([]);
        hub.own_says("1", true);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(talking(&mut events), []);
        assert_eq!(
            within(&mut events, 2, 2000).await,
            [("1".to_owned(), false), ("1".to_owned(), true)]
        );
    }

    #[test]
    fn delays_are_kept_within_the_limit() {
        let hub = Hub::new();
        hub.set_voice_delays([("1".to_owned(), 9000), ("2".to_owned(), 0)]);
        let delays = hub.delays.lock().expect("delays").clone();
        assert_eq!(delays, BTreeMap::from([("1".to_owned(), MAX_DELAY_MS)]));
    }
}
