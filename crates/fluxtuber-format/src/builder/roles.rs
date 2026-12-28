//! What each full-canvas layer of the simple editor does, guessed from its name and chosen by
//! hand: when it shows (talking, silent, blinking, microphone or sound off, screaming).

use crate::manifest::{Part, Visibility, Vowel};

/// When a full-canvas layer is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerRole {
    /// Always drawn.
    #[default]
    Always,
    /// Only while talking.
    MouthOpen,
    /// Only while silent.
    MouthClosed,
    /// Only while the eyes are open.
    EyesOpen,
    /// Only while blinking.
    EyesClosed,
    /// Only while the microphone is off in Fluxer, like a crossed-out microphone.
    MicOff,
    /// Only while sound is off in Fluxer, like crossed-out headphones.
    SoundOff,
    /// A wide-open mouth shown only while screaming, instead of the talking mouth.
    Scream,
}

/// When a layer shows: mouth, eyes, microphone, sound, screaming.
pub(super) struct Shown {
    pub(super) mouth: Visibility,
    pub(super) eyes: Visibility,
    pub(super) mic: Visibility,
    pub(super) sound: Visibility,
    pub(super) scream: Visibility,
}

impl LayerRole {
    /// All roles in the order the editors list them.
    pub const ALL: [Self; 8] = [
        Self::Always,
        Self::MouthOpen,
        Self::MouthClosed,
        Self::Scream,
        Self::EyesOpen,
        Self::EyesClosed,
        Self::MicOff,
        Self::SoundOff,
    ];

    /// The role's name in the server's replies and the web page.
    pub fn key(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::MouthOpen => "mouth_open",
            Self::MouthClosed => "mouth_closed",
            Self::EyesOpen => "eyes_open",
            Self::EyesClosed => "eyes_closed",
            Self::MicOff => "mic_off",
            Self::SoundOff => "sound_off",
            Self::Scream => "scream",
        }
    }

    /// The role with this [`key`](Self::key).
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.key() == key)
    }

    /// Guesses the role from a file name, in English and Ukrainian, like the web editor.
    pub fn guess(file_name: &str) -> Self {
        let name = file_name.to_lowercase();
        let any = |words: &[&str]| words.iter().any(|w| name.contains(w));
        let closed = any(&["clos", "shut", "закр", "заплющ", "blink", "морг"]);
        if any(&["deaf", "headphone", "навушн", "глух"]) {
            return Self::SoundOff;
        }
        if any(&["mute", "mic", "мікро", "микро"]) {
            return Self::MicOff;
        }
        if any(&["eye", "оч", "blink", "морг"]) {
            return if closed {
                Self::EyesClosed
            } else {
                Self::EyesOpen
            };
        }
        if any(&["scream", "shout", "yell", "крик", "крич", "вереск"]) {
            return Self::Scream;
        }
        if guess_vowel(file_name).is_some() {
            return Self::MouthOpen;
        }
        if any(&["mouth", "рот", "губ"]) {
            return if any(&["open", "talk", "відкр", "говор"]) {
                Self::MouthOpen
            } else {
                Self::MouthClosed
            };
        }
        Self::Always
    }

    /// The role a part has, when its settings are exactly one of the roles.
    pub fn of(part: &Part) -> Option<Self> {
        Self::ALL.into_iter().find(|role| {
            let s = role.shown();
            (part.mouth, part.eyes, part.mic, part.sound, part.scream)
                == (s.mouth, s.eyes, s.mic, s.sound, s.scream)
        })
    }

    /// Sets when a part shows: mouth, eyes, microphone and sound, by this role. Only a talking
    /// mouth can be a mouth for a vowel, so any other role drops the part's vowel.
    pub fn apply(self, part: &mut Part) {
        if self != Self::MouthOpen {
            part.vowel = None;
        }
        let s = self.shown();
        part.mouth = s.mouth;
        part.eyes = s.eyes;
        part.mic = s.mic;
        part.sound = s.sound;
        part.scream = s.scream;
    }

    pub(super) fn shown(self) -> Shown {
        let mut s = Shown {
            mouth: Visibility::Any,
            eyes: Visibility::Any,
            mic: Visibility::Any,
            sound: Visibility::Any,
            scream: Visibility::Any,
        };
        match self {
            Self::Always => {}
            Self::MouthOpen => s.mouth = Visibility::Open,
            Self::MouthClosed => s.mouth = Visibility::Closed,
            Self::EyesOpen => s.eyes = Visibility::Open,
            Self::EyesClosed => s.eyes = Visibility::Closed,
            Self::MicOff => s.mic = Visibility::Closed,
            Self::SoundOff => s.sound = Visibility::Closed,
            Self::Scream => {
                s.mouth = Visibility::Open;
                s.scream = Visibility::Open;
            }
        }
        s
    }
}

/// Whether a layer's name says it is a tail, as a word of its own ("tail", "хвіст", "fox tail 2",
/// but not "details" or "ponytail"), so a tail drawn on its own can bend along its length.
pub fn guess_tail(name: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with("tail") || w.starts_with("хвіст") || w.starts_with("хвост"))
}

/// Whether a file name hints at hair, ears or a tail, which look good swaying.
pub fn guess_sway(file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    ["hair", "tail", "ear", "волос", "хвіст", "хвост", "вух"]
        .iter()
        .any(|w| name.contains(w))
}

/// The vowel a mouth's file or layer name is drawn for, in English and Ukrainian: a mouth word
/// ("mouth", "рот", "губи") and a word that is one vowel ("a", "ee", "oo", "е", "о"…), like
/// "mouth a.png", "рот_о" or "Mouth EE". Anything else is no vowel mouth.
pub fn guess_vowel(file_name: &str) -> Option<Vowel> {
    let name = file_name.to_lowercase();
    let stem = name
        .rsplit_once('.')
        .filter(|(_, ext)| {
            (1..=4).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .map_or(name.as_str(), |(stem, _)| stem);
    let words: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mouth = words
        .iter()
        .any(|w| w.starts_with("mouth") || w.starts_with("рот") || w.starts_with("губ"));
    if !mouth {
        return None;
    }
    words.iter().find_map(|w| match *w {
        "a" | "ah" | "а" => Some(Vowel::A),
        "i" | "ee" | "і" | "и" => Some(Vowel::I),
        "u" | "oo" | "w" | "у" => Some(Vowel::U),
        "e" | "eh" | "е" | "є" | "э" => Some(Vowel::E),
        "o" | "oh" | "о" => Some(Vowel::O),
        _ => None,
    })
}
