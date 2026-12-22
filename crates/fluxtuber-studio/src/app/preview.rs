//! What the editor's preview shows: the same choice of pictures the overlay makes
//! (`assets/overlay.js`) for a silent or talking, blinking, muted or deafened owner.

use fluxtuber_format::builder::{Draft, FrameSlot, Layer, LayerRole, Picture};

/// The owner's voice state in the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Voice {
    /// Microphone on.
    #[default]
    On,
    /// Microphone off.
    Muted,
    /// Sound off, which also counts as microphone off.
    Deafened,
}

/// How the preview avatar is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Look {
    pub talking: bool,
    pub blinking: bool,
    /// Talking very loudly: the scream pictures show instead of the talking ones.
    pub screaming: bool,
    pub voice: Voice,
}

impl Look {
    /// A muted person cannot be heard, so the avatar does not talk.
    fn speaks(self) -> bool {
        self.talking && self.voice == Voice::On
    }

    /// Screaming needs talking, and a muted person cannot be heard at all.
    fn screams(self) -> bool {
        self.speaks() && self.screaming
    }
}

/// The whole picture shown, for an avatar made of whole pictures.
pub fn frame(d: &Draft, look: Look) -> Option<&Picture> {
    let slot = |s: FrameSlot| d.frames[s.index()].as_ref();
    let own = match look.voice {
        Voice::Deafened => slot(FrameSlot::Deafened).or_else(|| slot(FrameSlot::Muted)),
        Voice::Muted => slot(FrameSlot::Muted),
        Voice::On => None,
    };
    let scream = look.screams().then(|| slot(FrameSlot::Scream)).flatten();
    own.or(scream).or_else(|| {
        let (open, closed) = if look.speaks() {
            (FrameSlot::Talk, FrameSlot::TalkBlink)
        } else {
            (FrameSlot::Idle, FrameSlot::Blink)
        };
        look.blinking
            .then(|| slot(closed))
            .flatten()
            .or_else(|| slot(open))
            .or_else(|| slot(FrameSlot::Idle))
    })
}

/// The layers shown, bottom first, for an avatar made of layers.
pub fn layers(d: &Draft, look: Look) -> Vec<&Layer> {
    let can_blink = d.layers.iter().any(|l| l.role == LayerRole::EyesClosed);
    // A scream mouth takes the place of the talking mouth, as in the overlay.
    let screams = look.screams() && d.layers.iter().any(|l| l.role == LayerRole::Scream);
    d.layers
        .iter()
        .filter(|l| match l.role {
            LayerRole::Always => true,
            LayerRole::MouthOpen => look.speaks() && !screams,
            LayerRole::Scream => screams,
            LayerRole::MouthClosed => !look.speaks(),
            LayerRole::EyesOpen => !look.blinking || !can_blink,
            LayerRole::EyesClosed => look.blinking,
            LayerRole::MicOff => look.voice != Voice::On,
            LayerRole::SoundOff => look.voice == Voice::Deafened,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(name: &str) -> Picture {
        Picture {
            file_name: name.into(),
            bytes: Vec::new(),
        }
    }

    fn shown(d: &Draft, look: Look) -> &str {
        frame(d, look).map_or("", |p| p.file_name.as_str())
    }

    #[test]
    fn frames_follow_the_overlay() {
        let mut d = Draft::default();
        for (slot, name) in [
            (FrameSlot::Idle, "idle"),
            (FrameSlot::Talk, "talk"),
            (FrameSlot::Muted, "muted"),
        ] {
            d.frames[slot.index()] = Some(picture(name));
        }
        let talking = Look {
            talking: true,
            ..Look::default()
        };
        assert_eq!(shown(&d, talking), "talk");
        // No blinking pictures: the open-eyed one stays.
        let blink = Look {
            blinking: true,
            ..talking
        };
        assert_eq!(shown(&d, blink), "talk");
        let muted = Look {
            voice: Voice::Muted,
            ..talking
        };
        assert_eq!(shown(&d, muted), "muted");
        let deaf = Look {
            voice: Voice::Deafened,
            ..talking
        };
        assert_eq!(shown(&d, deaf), "muted", "no own deafened picture");
        d.frames[FrameSlot::Muted.index()] = None;
        assert_eq!(
            shown(&d, muted),
            "idle",
            "muted without own picture is silent"
        );
    }

    #[test]
    fn layers_follow_the_overlay() {
        let layer = |name: &str, role| Layer {
            name: name.into(),
            picture: picture(name),
            role,
            wobble: false,
            stays: false,
        };
        let d = Draft {
            layered: true,
            layers: vec![
                layer("body", LayerRole::Always),
                layer("open", LayerRole::MouthOpen),
                layer("shut", LayerRole::MouthClosed),
                layer("eyes", LayerRole::EyesOpen),
                layer("mic", LayerRole::MicOff),
                layer("deaf", LayerRole::SoundOff),
            ],
            ..Draft::default()
        };
        let names = |look| {
            layers(&d, look)
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let talking = Look {
            talking: true,
            ..Look::default()
        };
        assert_eq!(names(talking), "body,open,eyes");
        // No closed-eyes layer: the open eyes stay while blinking.
        assert_eq!(
            names(Look {
                blinking: true,
                ..talking
            }),
            "body,open,eyes"
        );
        let deaf = Look {
            voice: Voice::Deafened,
            ..talking
        };
        assert_eq!(names(deaf), "body,shut,eyes,mic,deaf");
    }

    #[test]
    fn screaming_shows_the_scream_picture_or_mouth() {
        let mut d = Draft::default();
        for (slot, name) in [
            (FrameSlot::Idle, "idle"),
            (FrameSlot::Talk, "talk"),
            (FrameSlot::Scream, "scream"),
        ] {
            d.frames[slot.index()] = Some(picture(name));
        }
        let screaming = Look {
            talking: true,
            screaming: true,
            ..Look::default()
        };
        assert_eq!(shown(&d, screaming), "scream");
        let muted = Look {
            voice: Voice::Muted,
            ..screaming
        };
        assert_eq!(shown(&d, muted), "idle", "a muted person is not heard");
        let layer = |name: &str, role| Layer {
            name: name.into(),
            picture: picture(name),
            role,
            wobble: false,
            stays: false,
        };
        d.layered = true;
        d.layers = vec![
            layer("open", LayerRole::MouthOpen),
            layer("shut", LayerRole::MouthClosed),
        ];
        let names = |d: &Draft, look| {
            layers(d, look)
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(
            names(&d, screaming),
            "open",
            "no scream mouth: the talking one stays"
        );
        d.layers.push(layer("scream", LayerRole::Scream));
        assert_eq!(names(&d, screaming), "scream");
    }
}
