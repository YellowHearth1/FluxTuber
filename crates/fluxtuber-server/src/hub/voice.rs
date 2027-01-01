//! Who is in voice and whose microphone speaks: presence from the bot, microphone pages and
//! guests' own microphones.

use std::sync::atomic::Ordering;

use super::{Event, Hub, Switch};
use crate::presence::Presence;

impl Hub {
    /// Records who is in voice and tells the overlays when that changed.
    pub fn set_presence(&self, presence: Presence) {
        {
            let mut current = self.presence.lock().unwrap_or_else(|p| p.into_inner());
            if *current == presence {
                return;
            }
            *current = presence;
        }
        let _ = self.sender.send(Event::Presence(self.presence()));
    }

    /// Who is in voice now, with people whose microphone page is switched off counted as muted,
    /// and people of linked rooms while their link is up.
    pub fn presence(&self) -> Presence {
        let mut presence = self.presence_here();
        let linked = self.linked_on.lock().unwrap_or_else(|p| p.into_inner());
        presence.in_voice.extend(linked.keys().cloned());
        presence
    }

    /// [`Hub::presence`] without the people of linked rooms: who this room itself has.
    pub fn presence_here(&self) -> Presence {
        let mut presence = self
            .presence
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let off = self.mic_muted.lock().unwrap_or_else(|p| p.into_inner());
        presence.muted.extend(off.iter().cloned());
        let guests = self.guests_on.lock().unwrap_or_else(|p| p.into_inner());
        presence.in_voice.extend(guests.keys().cloned());
        presence
    }

    /// Someone's own microphone started (`true`) or stopped speaking for them.
    pub fn own_mic(&self, fluxer_user_id: &str, on: bool) {
        let mut mics = self.own_mics.lock().unwrap_or_else(|p| p.into_inner());
        let count = mics.entry(fluxer_user_id.to_owned()).or_insert(0);
        if on {
            *count += 1;
        } else {
            *count = count.saturating_sub(1);
        }
        if *count == 0 {
            mics.remove(fluxer_user_id);
        }
        drop(mics);
        self.decide(fluxer_user_id);
    }

    /// Whether someone's own microphone speaks for them now (DESIGN.md §3: it wins over
    /// Fluxer voice while it is connected).
    pub fn has_own_mic(&self, fluxer_user_id: &str) -> bool {
        self.own_mics
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(fluxer_user_id)
    }

    /// How many of a guest's devices have their microphone connected now.
    pub fn guest_devices(&self, fluxer_user_id: &str) -> usize {
        self.guests_on
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(fluxer_user_id)
            .copied()
            .unwrap_or(0)
    }

    /// A guest's microphone connected (`true`) or went away; they count as in voice while one
    /// of their devices is connected. The host's window hears of every device that comes or goes.
    pub fn set_guest_connected(&self, fluxer_user_id: &str, on: bool) {
        let changed = {
            let mut guests = self.guests_on.lock().unwrap_or_else(|p| p.into_inner());
            let count = guests.entry(fluxer_user_id.to_owned()).or_insert(0);
            let before = *count > 0;
            if on {
                *count += 1;
            } else {
                *count = count.saturating_sub(1);
            }
            let after = *count > 0;
            if !after {
                guests.remove(fluxer_user_id);
            }
            before != after
        };
        if changed {
            let _ = self.sender.send(Event::Presence(self.presence()));
        }
        self.room_changed();
    }

    /// Records that a linked room brought someone onto this stream (`true`) or took them away:
    /// they count as in voice, like a guest with a microphone, while the link is up.
    pub fn set_linked_on(&self, fluxer_user_id: &str, on: bool) {
        let changed = {
            let mut linked = self.linked_on.lock().unwrap_or_else(|p| p.into_inner());
            let count = linked.entry(fluxer_user_id.to_owned()).or_insert(0);
            let before = *count > 0;
            if on {
                *count += 1;
            } else {
                *count = count.saturating_sub(1);
            }
            let after = *count > 0;
            if !after {
                linked.remove(fluxer_user_id);
            }
            before != after
        };
        if changed {
            let _ = self.sender.send(Event::Presence(self.presence()));
        }
    }

    /// Records that someone's microphone page is switched off (`true`) or on again, and tells
    /// the overlays when that changed.
    pub fn set_mic_muted(&self, fluxer_user_id: &str, muted: bool) {
        let changed = {
            let mut off = self.mic_muted.lock().unwrap_or_else(|p| p.into_inner());
            if muted {
                off.insert(fluxer_user_id.to_owned())
            } else {
                off.remove(fluxer_user_id)
            }
        };
        if changed {
            let _ = self.sender.send(Event::Presence(self.presence()));
        }
    }

    /// Passes a hold-to-talk or microphone switch to the microphone pages.
    pub fn mic_control(&self, fluxer_user_id: &str, hold: Option<bool>, mute: Option<Switch>) {
        let _ = self.sender.send(Event::MicControl {
            fluxer_user_id: fluxer_user_id.to_owned(),
            hold,
            mute,
        });
    }

    /// A microphone page connected (`true`) or went away.
    pub fn mic_page(&self, open: bool) {
        if open {
            self.mic_pages.fetch_add(1, Ordering::Relaxed);
        } else {
            self.mic_pages.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// How many microphone pages are connected now.
    pub fn mic_pages(&self) -> usize {
        self.mic_pages.load(Ordering::Relaxed)
    }

    /// An overlay connected (`true`) or went away.
    pub fn overlay(&self, open: bool) {
        if open {
            self.overlays.fetch_add(1, Ordering::Relaxed);
        } else {
            self.overlays.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// How many overlays are connected now, so the window can tell that OBS shows one.
    pub fn overlays(&self) -> usize {
        self.overlays.load(Ordering::Relaxed)
    }
}
