//! Building an avatar from plain pictures, the way the simple editors do it.
//!
//! The studio's native editor and the web editor (`assets/editor-core.js`) make the same files
//! from the same choices: 2–4 whole frames, or full-canvas layers with a role each. Effect sizes
//! are tuned for a 1080 canvas and scaled to the chosen one.

use std::collections::BTreeMap;

use crate::archive::{AvatarArchive, ImageKind};
use crate::manifest::{
    AvatarBody, Blink, Bounce, BounceKind, Canvas, Effects, FORMAT_ID, FORMAT_VERSION, Frames, Hop,
    MAX_NAME_CHARS, Manifest, Part, Rig, Scream, Visibility, Wobble,
};

/// Square canvas sizes offered by the editors, smallest first.
pub const CANVAS_PRESETS: [u32; 5] = [720, 1080, 1440, 2160, 4320];

/// The canvas to take when unsure.
pub const DEFAULT_CANVAS: u32 = 1080;

/// Canvas the effect sizes below are tuned for.
const REFERENCE_CANVAS: f32 = 1080.0;
const BOUNCE_HEIGHT: f32 = 12.0;
const BOUNCE_MS: u32 = 250;
const DIM_WHEN_SILENT: f32 = 0.6;
const BLINK_MS: u32 = 150;
/// Offered blink intervals in milliseconds: often, usual, rarely.
pub const BLINK_INTERVALS: [u32; 3] = [2500, 4000, 6000];
const DEFAULT_BLINK_INTERVAL: u32 = 4000;
/// The usual jump when speech starts, sized for a square canvas of this many pixels.
pub fn bounce(canvas: u32) -> Bounce {
    Bounce {
        height_px: scaled(BOUNCE_HEIGHT, canvas),
        duration_ms: BOUNCE_MS,
        kind: BounceKind::Start,
    }
}

/// A soft sway for hair, ears or a tail: a few pixels, slower than speech.
const WOBBLE: Wobble = Wobble {
    x_amp: 4.0,
    x_freq: 0.6,
    y_amp: 2.0,
    y_freq: 0.9,
};
/// Most layers the simple editor takes.
pub const MAX_LAYERS: usize = 64;
/// Longest layer name kept in the file.
const MAX_LAYER_NAME: usize = 64;

/// A picture the person chose, with the name of the file it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// File name as the person knows it, for messages.
    pub file_name: String,
    /// The file's bytes.
    pub bytes: Vec<u8>,
}

/// Number of whole-picture slots.
pub const FRAME_SLOTS: usize = 7;

/// The whole-picture slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameSlot {
    /// Silent, eyes open. Required.
    Idle,
    /// Talking, eyes open. Required.
    Talk,
    /// Silent, eyes closed.
    Blink,
    /// Talking, eyes closed.
    TalkBlink,
    /// Microphone off in Fluxer.
    Muted,
    /// Sound off in Fluxer.
    Deafened,
    /// Screaming: drawn instead of the talking pictures when the voice is very loud.
    Scream,
}

impl FrameSlot {
    /// All slots in the order the editors show them.
    pub const ALL: [Self; FRAME_SLOTS] = [
        Self::Idle,
        Self::Talk,
        Self::Blink,
        Self::TalkBlink,
        Self::Muted,
        Self::Deafened,
        Self::Scream,
    ];

    fn stem(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Talk => "talk",
            Self::Blink => "blink",
            Self::TalkBlink => "talk-blink",
            Self::Muted => "muted",
            Self::Deafened => "deafened",
            Self::Scream => "scream",
        }
    }

    /// Position in [`Draft::frames`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// Whether the avatar cannot be made without this slot.
    pub fn required(self) -> bool {
        matches!(self, Self::Idle | Self::Talk)
    }

    /// Where a picture dropped on the list of frames goes. A file named like a muted microphone
    /// or headphones goes to its own slot; anything else to the first empty talking or blinking
    /// slot, so a fifth dropped picture never ends up as the muted one by accident.
    pub fn for_dropped(file_name: &str, taken: impl Fn(Self) -> bool) -> Option<Self> {
        let own = match LayerRole::guess(file_name) {
            LayerRole::MicOff => Some(Self::Muted),
            LayerRole::SoundOff => Some(Self::Deafened),
            LayerRole::Scream => Some(Self::Scream),
            _ => None,
        };
        own.filter(|s| !taken(*s)).or_else(|| {
            [Self::Idle, Self::Talk, Self::Blink, Self::TalkBlink]
                .into_iter()
                .find(|s| !taken(*s))
        })
    }
}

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
struct Shown {
    mouth: Visibility,
    eyes: Visibility,
    mic: Visibility,
    sound: Visibility,
    scream: Visibility,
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

    /// Sets when a part shows: mouth, eyes, microphone and sound, by this role.
    pub fn apply(self, part: &mut Part) {
        let s = self.shown();
        part.mouth = s.mouth;
        part.eyes = s.eyes;
        part.mic = s.mic;
        part.sound = s.sound;
        part.scream = s.scream;
    }

    fn shown(self) -> Shown {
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

/// Whether a file name hints at hair, ears or a tail, which look good swaying.
pub fn guess_sway(file_name: &str) -> bool {
    let name = file_name.to_lowercase();
    ["hair", "tail", "ear", "волос", "хвіст", "хвост", "вух"]
        .iter()
        .any(|w| name.contains(w))
}

/// One full-canvas layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// Name shown in editors.
    pub name: String,
    /// The picture, as big as the canvas.
    pub picture: Picture,
    /// When it is drawn.
    pub role: LayerRole,
    /// Sways gently.
    pub wobble: bool,
}

/// Everything the person chose in the editor. Both kinds of pictures are kept, so switching
/// between them loses nothing; `layered` says which one is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Avatar name.
    pub name: String,
    /// Who drew it; empty for nobody.
    pub author: String,
    /// One of [`CANVAS_PRESETS`].
    pub canvas: u32,
    /// Make layers instead of whole frames.
    pub layered: bool,
    /// Whole pictures, indexed by [`FrameSlot::index`].
    pub frames: [Option<Picture>; FRAME_SLOTS],
    /// Layers, bottom first.
    pub layers: Vec<Layer>,
    /// Jump when speech starts.
    pub bounce: bool,
    /// Darker while silent.
    pub dim: bool,
    /// One of [`BLINK_INTERVALS`].
    pub blink_interval_ms: u32,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            author: String::new(),
            canvas: 1080,
            layered: false,
            frames: Default::default(),
            layers: Vec::new(),
            bounce: true,
            dim: true,
            blink_interval_ms: DEFAULT_BLINK_INTERVAL,
        }
    }
}

impl Draft {
    /// Whether any picture was added, so closing would lose work.
    pub fn has_pictures(&self) -> bool {
        self.frames.iter().any(Option::is_some) || !self.layers.is_empty()
    }
}

/// Something the person has to fix before the avatar can be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The name is empty or too long.
    Name,
    /// The canvas is not one of the presets.
    Canvas,
    /// A required frame is missing.
    MissingFrame(FrameSlot),
    /// No layers at all.
    NoLayers,
    /// More than [`MAX_LAYERS`] layers.
    TooManyLayers,
    /// A file is not a PNG, GIF or WebP picture.
    NotPicture(String),
    /// The finished file broke a format rule (should not happen; the text says which).
    Format(String),
}

/// Something worth telling the person that does not stop the save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// A picture is not the canvas size: file name, width, height.
    Size(String, u32, u32),
    /// A talking-blink frame without a silent-blink frame does nothing.
    TalkBlinkAlone,
    /// No layer shows an open mouth, so the avatar will not talk.
    NoMouth,
}

/// A finished avatar and the notes about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// The avatar, ready for [`AvatarArchive::write`].
    pub archive: AvatarArchive,
    /// Things the person may want to fix.
    pub warnings: Vec<Warning>,
}

/// Width and height read from a PNG, GIF or WebP header, or `None` when it cannot tell.
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let be32 = |o: usize| Some(u32::from_be_bytes(bytes.get(o..o + 4)?.try_into().ok()?));
    let le16 = |o: usize| {
        Some(u32::from(u16::from_le_bytes(
            bytes.get(o..o + 2)?.try_into().ok()?,
        )))
    };
    let le24 = |o: usize| {
        let b = bytes.get(o..o + 3)?;
        Some(u32::from(b[0]) | u32::from(b[1]) << 8 | u32::from(b[2]) << 16)
    };
    match ImageKind::sniff(bytes)? {
        ImageKind::Png => Some((be32(16)?, be32(20)?)),
        ImageKind::Gif => Some((le16(6)?, le16(8)?)),
        ImageKind::Webp => match bytes.get(12..16)? {
            b"VP8X" => Some((le24(24)? + 1, le24(27)? + 1)),
            b"VP8L" => {
                let bits = u32::from_le_bytes(bytes.get(21..25)?.try_into().ok()?);
                Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1))
            }
            b"VP8 " => Some((le16(26)? & 0x3fff, le16(28)? & 0x3fff)),
            _ => None,
        },
    }
}

/// The hop the editors give a part when it is first asked to hop: about two percent of the
/// canvas high, squashing a tenth, a quarter of a second long.
pub fn hop(canvas: u32) -> Hop {
    Hop {
        height_px: scaled(20.0, canvas),
        squash: 0.1,
        duration_ms: 250,
    }
}

/// The soft sway the editors give hair, ears or a tail, sized for a canvas of this side.
pub fn sway(canvas: u32) -> Wobble {
    Wobble {
        x_amp: scaled(WOBBLE.x_amp, canvas),
        y_amp: scaled(WOBBLE.y_amp, canvas),
        ..WOBBLE
    }
}

fn scaled(value: f32, canvas: u32) -> f32 {
    // Canvas sizes are at most 2160, exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let canvas = canvas as f32;
    (value * canvas / REFERENCE_CANVAS * 100.0).round() / 100.0
}

/// Checks one picture and gives its path inside the archive.
fn entry(
    picture: &Picture,
    stem: &str,
    canvas: u32,
    images: &mut Option<BTreeMap<String, Vec<u8>>>,
    warnings: &mut Vec<Warning>,
) -> Result<String, Problem> {
    let kind = ImageKind::sniff(&picture.bytes)
        .ok_or_else(|| Problem::NotPicture(picture.file_name.clone()))?;
    if let Some((w, h)) = picture_size(&picture.bytes)
        && (w != canvas || h != canvas)
    {
        warnings.push(Warning::Size(picture.file_name.clone(), w, h));
    }
    let ext = match kind {
        ImageKind::Png => "png",
        ImageKind::Gif => "gif",
        ImageKind::Webp => "webp",
    };
    let path = format!("images/{stem}.{ext}");
    if let Some(images) = images {
        images.insert(path.clone(), picture.bytes.clone());
    }
    Ok(path)
}

fn frames(
    slots: &[Option<Picture>; FRAME_SLOTS],
    canvas: u32,
    images: &mut Option<BTreeMap<String, Vec<u8>>>,
    warnings: &mut Vec<Warning>,
) -> Result<(AvatarBody, Can), Problem> {
    let mut path = |slot: FrameSlot| -> Result<Option<String>, Problem> {
        match &slots[slot.index()] {
            Some(p) => entry(p, slot.stem(), canvas, images, warnings).map(Some),
            None if slot.required() => Err(Problem::MissingFrame(slot)),
            None => Ok(None),
        }
    };
    let idle = path(FrameSlot::Idle)?.unwrap_or_default();
    let talk = path(FrameSlot::Talk)?.unwrap_or_default();
    let blink = path(FrameSlot::Blink)?;
    let talk_blink = path(FrameSlot::TalkBlink)?;
    let muted = path(FrameSlot::Muted)?;
    let deafened = path(FrameSlot::Deafened)?;
    let scream = path(FrameSlot::Scream)?;
    if talk_blink.is_some() && blink.is_none() {
        warnings.push(Warning::TalkBlinkAlone);
    }
    let can = Can {
        blink: blink.is_some(),
        scream: scream.is_some(),
    };
    let body = AvatarBody::Frames(Frames {
        idle,
        talk,
        blink,
        talk_blink,
        muted,
        deafened,
        scream,
    });
    Ok((body, can))
}

fn layers(
    list: &[Layer],
    canvas: u32,
    images: &mut Option<BTreeMap<String, Vec<u8>>>,
    warnings: &mut Vec<Warning>,
) -> Result<(AvatarBody, Can), Problem> {
    if list.is_empty() {
        return Err(Problem::NoLayers);
    }
    if list.len() > MAX_LAYERS {
        return Err(Problem::TooManyLayers);
    }
    let wobble = sway(canvas);
    let mut parts = Vec::with_capacity(list.len());
    for (index, layer) in list.iter().enumerate() {
        let n = index + 1;
        let image = entry(
            &layer.picture,
            &format!("layer-{n:02}"),
            canvas,
            images,
            warnings,
        )?;
        let shown = layer.role.shown();
        // Every layer covers the whole canvas, so it sits at the corner with no pivot.
        parts.push(Part {
            id: format!("p{n}"),
            name: layer.name.trim().chars().take(MAX_LAYER_NAME).collect(),
            parent: None,
            image: Some(image),
            x: 0.0,
            y: 0.0,
            pivot_x: 0.0,
            pivot_y: 0.0,
            rotation_deg: 0.0,
            scale: 1.0,
            z: i32::try_from(index).unwrap_or(i32::MAX),
            mouth: shown.mouth,
            eyes: shown.eyes,
            mic: shown.mic,
            sound: shown.sound,
            scream: shown.scream,
            wobble: layer.wobble.then_some(wobble),
            hop: None,
            spin: None,
            breathe: None,
            flip_x: false,
            flip_y: false,
            opacity: 1.0,
            blend: crate::Blend::Normal,
            ignore_bounce: false,
        });
    }
    let has = |role| list.iter().any(|l| l.role == role);
    if !has(LayerRole::MouthOpen) {
        warnings.push(Warning::NoMouth);
    }
    let can = Can {
        blink: has(LayerRole::EyesClosed),
        scream: has(LayerRole::Scream),
    };
    Ok((AvatarBody::Rig(Rig { parts }), can))
}

/// What the pictures of an avatar let it do.
struct Can {
    blink: bool,
    scream: bool,
}

/// The usual screaming: from three quarters of the way to full loudness, with a small shake.
pub fn scream(canvas: u32) -> Scream {
    Scream {
        level: 0.75,
        shake_px: scaled(4.0, canvas),
    }
}

/// Turns the editor's choices into an avatar.
pub fn build(draft: &Draft) -> Result<Built, Problem> {
    let mut images = Some(BTreeMap::new());
    let (manifest, warnings) = assemble(draft, &mut images)?;
    Ok(Built {
        archive: AvatarArchive {
            manifest,
            images: images.unwrap_or_default(),
        },
        warnings,
    })
}

/// What [`build`] would say, without copying any picture: cheap enough to run on every redraw.
pub fn check(draft: &Draft) -> Result<Vec<Warning>, Problem> {
    assemble(draft, &mut None).map(|(_, warnings)| warnings)
}

fn assemble(
    draft: &Draft,
    images: &mut Option<BTreeMap<String, Vec<u8>>>,
) -> Result<(Manifest, Vec<Warning>), Problem> {
    let name = draft.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(Problem::Name);
    }
    if !CANVAS_PRESETS.contains(&draft.canvas) {
        return Err(Problem::Canvas);
    }
    let canvas = draft.canvas;
    let mut warnings = Vec::new();
    let (avatar, can) = if draft.layered {
        layers(&draft.layers, canvas, images, &mut warnings)?
    } else {
        frames(&draft.frames, canvas, images, &mut warnings)?
    };
    let interval_ms = if BLINK_INTERVALS.contains(&draft.blink_interval_ms) {
        draft.blink_interval_ms
    } else {
        DEFAULT_BLINK_INTERVAL
    };
    let author = draft.author.trim();
    let manifest = Manifest {
        format: FORMAT_ID.into(),
        format_version: FORMAT_VERSION,
        name: name.into(),
        author: (!author.is_empty()).then(|| author.chars().take(MAX_NAME_CHARS).collect()),
        owner_fluxer_id: None,
        canvas: Canvas {
            width: canvas,
            height: canvas,
        },
        avatar,
        effects: Effects {
            bounce_on_talk: draft.bounce.then(|| bounce(canvas)),
            brighten_on_talk: None,
            dim_when_silent: draft.dim.then_some(DIM_WHEN_SILENT),
            scream: can.scream.then(|| scream(canvas)),
            pixel_art: false,
            blink: can.blink.then_some(Blink {
                interval_ms,
                duration_ms: BLINK_MS,
            }),
        },
        chroma_key: None,
        costumes: Vec::new(),
        anchors: None,
        expressions: Vec::new(),
        toggles: Vec::new(),
    };
    manifest
        .validate()
        .map_err(|e| Problem::Format(e.to_string()))?;
    Ok((manifest, warnings))
}

#[cfg(test)]
#[path = "builder_tests.rs"]
mod tests;
