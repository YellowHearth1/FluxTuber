//! Where talking comes from (docs/instance-voice/DESIGN.md §3): Fluxer voice and the person's
//! own microphone each say whether someone talks, and the person's choice, «Звідки брати
//! голос», decides which of them the avatar follows.

use std::collections::BTreeMap;
use std::time::Duration;

use fluxtuber_format::Vowel;
use serde::{Deserialize, Serialize};

use super::Hub;

/// A microphone that says someone talks and then sends nothing for this long is taken as gone
/// quiet (DESIGN §3, stale guard): a frozen tab or a lost network does not leave a mouth open.
pub const STALE: Duration = Duration::from_secs(2);
/// While someone talks, a microphone repeats where it stands at least this often.
pub const KEEP: Duration = Duration::from_secs(1);

/// Which source someone's avatar follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFrom {
    /// Their own microphone while it is connected, otherwise Fluxer voice.
    #[default]
    Auto,
    /// Only their own microphone: the microphone page or a guest's browser.
    Mic,
    /// Only Fluxer voice.
    Fluxer,
    /// Talking when either says so.
    Any,
}

impl VoiceFrom {
    /// The default, which the roster leaves out.
    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }
}

/// What each source says about one person now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Heard {
    fluxer: bool,
    own: bool,
}

impl Hub {
    /// Replaces everyone's choice of source and works out again who talks. People left out
    /// follow [`VoiceFrom::Auto`].
    pub fn set_voice_rules(&self, rules: impl IntoIterator<Item = (String, VoiceFrom)>) {
        let rules: BTreeMap<String, VoiceFrom> =
            rules.into_iter().filter(|(_, r)| !r.is_auto()).collect();
        *self.voice_rules.lock().unwrap_or_else(|p| p.into_inner()) = rules;
        let people: Vec<String> = self
            .heard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .keys()
            .cloned()
            .collect();
        for id in people {
            self.decide(&id);
        }
    }

    /// Fluxer voice says someone started (`true`) or stopped talking.
    pub fn fluxer_says(&self, fluxer_user_id: &str, on: bool) {
        self.hear(fluxer_user_id, |h| h.fluxer = on);
    }

    /// Someone's own microphone says they started (`true`) or stopped talking.
    pub fn own_says(&self, fluxer_user_id: &str, on: bool) {
        self.hear(fluxer_user_id, |h| h.own = on);
    }

    /// How loud someone's own microphone hears them, from 0 to 1; dropped when the avatar
    /// follows Fluxer voice only.
    pub fn own_level(&self, fluxer_user_id: &str, level: f32) {
        if self.own_counts(fluxer_user_id) {
            self.set_level(fluxer_user_id, level);
        }
    }

    /// The vowel someone's own microphone hears; dropped like [`Hub::own_level`].
    pub fn own_vowel(&self, fluxer_user_id: &str, vowel: Option<Vowel>) {
        if self.own_counts(fluxer_user_id) {
            self.set_vowel(fluxer_user_id, vowel);
        }
    }

    fn own_counts(&self, fluxer_user_id: &str) -> bool {
        self.rule(fluxer_user_id) != VoiceFrom::Fluxer
    }

    /// How loud someone is in Fluxer voice, from 0 to 1, as the listening overlay hears it;
    /// dropped while their own microphone is what makes them talk.
    pub fn fluxer_level(&self, fluxer_user_id: &str, level: f32) {
        if self.fluxer_counts(fluxer_user_id) {
            self.set_level(fluxer_user_id, level);
        }
    }

    /// The vowel heard in someone's Fluxer voice; dropped like [`Hub::fluxer_level`].
    pub fn fluxer_vowel(&self, fluxer_user_id: &str, vowel: Option<Vowel>) {
        if self.fluxer_counts(fluxer_user_id) {
            self.set_vowel(fluxer_user_id, vowel);
        }
    }

    fn fluxer_counts(&self, fluxer_user_id: &str) -> bool {
        match self.rule(fluxer_user_id) {
            VoiceFrom::Auto => !self.has_own_mic(fluxer_user_id),
            VoiceFrom::Mic => false,
            VoiceFrom::Fluxer | VoiceFrom::Any => true,
        }
    }

    pub(super) fn rule(&self, fluxer_user_id: &str) -> VoiceFrom {
        self.voice_rules
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(fluxer_user_id)
            .copied()
            .unwrap_or_default()
    }

    fn hear(&self, fluxer_user_id: &str, change: impl FnOnce(&mut Heard)) {
        {
            let mut heard = self.heard.lock().unwrap_or_else(|p| p.into_inner());
            let entry = heard.entry(fluxer_user_id.to_owned()).or_default();
            change(entry);
        }
        self.decide(fluxer_user_id);
    }

    /// Works out from the sources and the person's choice whether they talk, and tells the
    /// overlays. People both sources call quiet are forgotten.
    pub(super) fn decide(&self, fluxer_user_id: &str) {
        let heard = {
            let mut all = self.heard.lock().unwrap_or_else(|p| p.into_inner());
            let heard = all.get(fluxer_user_id).copied().unwrap_or_default();
            if heard == Heard::default() {
                all.remove(fluxer_user_id);
            }
            heard
        };
        let talks = match self.rule(fluxer_user_id) {
            VoiceFrom::Auto if self.has_own_mic(fluxer_user_id) => heard.own,
            VoiceFrom::Auto | VoiceFrom::Fluxer => heard.fluxer,
            VoiceFrom::Mic => heard.own,
            VoiceFrom::Any => heard.own || heard.fluxer,
        };
        self.set_speaking(fluxer_user_id, talks);
        if !talks || !self.own_counts(fluxer_user_id) {
            self.set_level(fluxer_user_id, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_microphone_wins_while_connected_unless_the_person_chose() {
        let hub = Hub::new();
        hub.fluxer_says("1", true);
        assert!(hub.is_speaking("1"), "Fluxer voice alone");
        hub.own_mic("1", true);
        hub.own_says("1", false);
        assert!(!hub.is_speaking("1"), "the own microphone wins");
        hub.own_mic("1", false);
        hub.own_says("1", false);
        assert!(
            hub.is_speaking("1"),
            "back to Fluxer voice, which still hears them"
        );

        hub.set_voice_rules([("1".to_owned(), VoiceFrom::Mic)]);
        assert!(!hub.is_speaking("1"), "only the microphone, which is quiet");
        hub.set_voice_rules([("1".to_owned(), VoiceFrom::Any)]);
        assert!(hub.is_speaking("1"));
        hub.own_mic("1", true);
        hub.own_says("1", true);
        hub.fluxer_says("1", false);
        assert!(hub.is_speaking("1"), "either source");
        hub.set_voice_rules([("1".to_owned(), VoiceFrom::Fluxer)]);
        assert!(!hub.is_speaking("1"), "only Fluxer, which is quiet");
        hub.own_level("1", 0.8);
        assert!(
            hub.levels.lock().expect("levels").is_empty(),
            "no level from the microphone"
        );
        hub.set_voice_rules([]);
        assert!(hub.is_speaking("1"), "auto with the microphone connected");
    }
}
