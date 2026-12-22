//! The `fluxtuber.json` manifest: what the avatar is made of and how it moves.
//!
//! The normative description lives in `docs/FORMAT.md`. Keep the two in step: every field added
//! here must be documented there, and the Python reference encoder in `tools/format/` must be able
//! to produce it.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::costume::{Anchors, Costume, costume_paths, validate_costumes};
use crate::error::{FormatError, Result};
use crate::expression::{self, Expression, Toggle, expression_paths};

mod rig_check;
use rig_check::validate_rig;

/// Value of the `format` field. Lets a reader reject JSON that only looks similar.
pub const FORMAT_ID: &str = "fluxtuber-avatar";

/// Newest format version this build reads and the version it writes.
pub const FORMAT_VERSION: u32 = 1;

/// Longest avatar name, in characters. Long enough for any real name, short enough for the UI.
pub const MAX_NAME_CHARS: usize = 100;

/// Largest canvas side in pixels. 8192 covers a 4K canvas with room for cropping margins.
pub const MAX_CANVAS_SIDE: u32 = 8192;

/// Most parts in one rig. PNGTuber Remix demo models use about 40; 512 leaves a lot of room
/// while keeping the overlay fast in the OBS browser.
pub const MAX_PARTS: usize = 512;

/// The whole manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always [`FORMAT_ID`].
    pub format: String,
    /// Format version the file was written with.
    pub format_version: u32,
    /// Name shown in the program, for example "Котик Мурчик".
    pub name: String,
    /// Who drew the avatar. Optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Fluxer user ID of the person this avatar belongs to, as a decimal string. Optional: it only
    /// pre-fills the field when a streamer imports a friend's file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_fluxer_id: Option<String>,
    /// Size of the drawing in pixels. Part positions are measured on this canvas.
    pub canvas: Canvas,
    /// The pictures and how they are put together.
    pub avatar: AvatarBody,
    /// Movements and colour changes.
    #[serde(default)]
    pub effects: Effects,
    /// Remove a solid background colour from every picture while drawing. Optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chroma_key: Option<ChromaKey>,
    /// Other looks of the avatar that effects can put on by name. Optional.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costumes: Vec<Costume>,
    /// Where effects aim on the canvas. Optional; missing points are guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchors: Option<Anchors>,
    /// Moods the streamer switches: other pictures, or parts swapped, shown or hidden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expressions: Vec<Expression>,
    /// Extras a rig wears on its own, like glasses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub toggles: Vec<Toggle>,
}

/// Chroma key: pixels close to `color` become transparent. The pictures in the file stay as
/// they were drawn, so the setting can be changed at any time.
///
/// Colours are compared by their Cb/Cr chroma (BT.709), so shadows on a green screen are
/// removed as well as its bright parts. All three numbers are on the same 0..1 scale as that
/// chroma distance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChromaKey {
    /// Background colour as `#rrggbb`.
    pub color: String,
    /// Pixels closer than this to the key colour disappear completely.
    #[serde(default = "default_similarity")]
    pub similarity: f32,
    /// Width of the soft edge after `similarity`, where pixels fade in.
    #[serde(default = "default_smoothness")]
    pub smoothness: f32,
    /// Width of the band after `similarity` where leftover background tint is greyed out.
    #[serde(default = "default_spill")]
    pub spill: f32,
}

/// Default for [`ChromaKey::similarity`]; removes a typical evenly lit green screen.
pub const DEFAULT_CHROMA_SIMILARITY: f32 = 0.4;
/// Default for [`ChromaKey::smoothness`]; a thin soft edge without a visible halo.
pub const DEFAULT_CHROMA_SMOOTHNESS: f32 = 0.08;
/// Default for [`ChromaKey::spill`]; greys out a faint green fringe.
pub const DEFAULT_CHROMA_SPILL: f32 = 0.1;

fn default_similarity() -> f32 {
    DEFAULT_CHROMA_SIMILARITY
}

fn default_smoothness() -> f32 {
    DEFAULT_CHROMA_SMOOTHNESS
}

fn default_spill() -> f32 {
    DEFAULT_CHROMA_SPILL
}

impl ChromaKey {
    /// Green screen with the default settings.
    pub fn green() -> Self {
        Self {
            color: "#00ff00".into(),
            similarity: DEFAULT_CHROMA_SIMILARITY,
            smoothness: DEFAULT_CHROMA_SMOOTHNESS,
            spill: DEFAULT_CHROMA_SPILL,
        }
    }

    /// Checks the colour and the ranges.
    pub fn validate(&self) -> Result<()> {
        let hex = self.color.strip_prefix('#').unwrap_or_default();
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(FormatError::InvalidValue(
                "chroma_key.color must look like #00ff00".into(),
            ));
        }
        let numbers = [self.similarity, self.smoothness, self.spill];
        if numbers.iter().any(|n| !(0.0..=1.0).contains(n)) {
            return Err(FormatError::InvalidValue(
                "chroma_key numbers must be between 0 and 1".into(),
            ));
        }
        Ok(())
    }
}

/// Canvas size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Canvas {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// The two kinds of avatar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AvatarBody {
    /// Two to four whole pictures.
    Frames(Frames),
    /// Many parts on a tree.
    Rig(Rig),
}

/// Whole-picture avatar: two required frames and two optional blink frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frames {
    /// Shown while silent, eyes open.
    pub idle: String,
    /// Shown while talking, eyes open.
    pub talk: String,
    /// Shown while silent, eyes closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blink: Option<String>,
    /// Shown while talking, eyes closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talk_blink: Option<String>,
    /// Shown instead of everything else while the microphone is off in Fluxer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<String>,
    /// Shown instead of everything else while sound is off in Fluxer; `muted` stands in for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deafened: Option<String>,
    /// Shown instead of `talk` and `talk_blink` while screaming (see [`Scream`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scream: Option<String>,
}

/// Multi-part avatar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rig {
    /// Parts in any order; `parent` links make the tree.
    pub parts: Vec<Part>,
}

/// One drawn piece (or an empty folder that only groups pieces).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Unique within the rig.
    pub id: String,
    /// Name shown in the editor.
    #[serde(default)]
    pub name: String,
    /// Id of the parent part. `None` puts the part at the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Picture path inside the archive. `None` makes a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Position of the part's pivot relative to the parent's pivot, in canvas pixels.
    #[serde(default)]
    pub x: f32,
    /// See [`Part::x`].
    #[serde(default)]
    pub y: f32,
    /// Pivot inside the picture, in picture pixels from its top-left corner.
    #[serde(default)]
    pub pivot_x: f32,
    /// See [`Part::pivot_x`].
    #[serde(default)]
    pub pivot_y: f32,
    /// Rotation in degrees, clockwise.
    #[serde(default)]
    pub rotation_deg: f32,
    /// Uniform scale, 1 means drawn size.
    #[serde(default = "one")]
    pub scale: f32,
    /// Drawing order among all parts: bigger numbers are drawn on top.
    #[serde(default)]
    pub z: i32,
    /// When the part is visible depending on the mouth.
    #[serde(default)]
    pub mouth: Visibility,
    /// When the part is visible depending on the eyes.
    #[serde(default)]
    pub eyes: Visibility,
    /// When the part is visible depending on the microphone: `open` while it is on, `closed`
    /// while it is off in Fluxer (sound off counts as off too).
    #[serde(default, skip_serializing_if = "Visibility::is_any")]
    pub mic: Visibility,
    /// When the part is visible depending on sound: `open` while the person hears, `closed`
    /// while sound is off in Fluxer.
    #[serde(default, skip_serializing_if = "Visibility::is_any")]
    pub sound: Visibility,
    /// When the part is visible depending on screaming (see [`Scream`]): `Open` only while
    /// screaming, `Closed` only while not. While the avatar screams, a talking mouth
    /// (`mouth: Open`, `scream: Any`) hides if the avatar has a part shown only while screaming.
    #[serde(default, skip_serializing_if = "Visibility::is_any")]
    pub scream: Visibility,
    /// Gentle constant swaying. Optional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wobble: Option<Wobble>,
    /// A hop when speech starts, with the picture squashing a little. Optional; children
    /// hop with the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hop: Option<Hop>,
    /// Turning all the time about the pivot, like a fan or a halo. Optional; children turn
    /// with the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin: Option<Spin>,
    /// Growing and shrinking a little all the time, like breathing. Optional; children
    /// follow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breathe: Option<Breathe>,
    /// Mirror the picture left to right around its own centre. Children are not mirrored.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    /// Mirror the picture top to bottom around its own centre. Children are not mirrored.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// How see-through the picture is, from 0 (not seen) to 1 (as drawn). Children keep their
    /// own.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f32,
    /// How the picture mixes with the parts drawn under it, like a layer's blend mode in a
    /// drawing program.
    #[serde(default, skip_serializing_if = "Blend::is_normal")]
    pub blend: Blend,
    /// Stays where it is while the whole avatar jumps (`effects.bounce_on_talk`), like a desk
    /// or a microphone in front of the character. Children stay with it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ignore_bounce: bool,
}

/// How a part's picture mixes with the parts drawn under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blend {
    /// Drawn over them.
    #[default]
    Normal,
    /// Darkens: shading drawn in colour.
    Multiply,
    /// Lightens: soft light and glow.
    Screen,
    /// Adds light: strong glow (Linear Dodge, Add).
    Add,
    /// Darkens the dark and lightens the light under it.
    Overlay,
}

impl Blend {
    pub fn is_normal(&self) -> bool {
        *self == Blend::Normal
    }
}

fn is_one(value: &f32) -> bool {
    *value == 1.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn one() -> f32 {
    1.0
}

/// When a part is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Always.
    #[default]
    Any,
    /// Only while open (mouth talking, eyes not blinking).
    Open,
    /// Only while closed (mouth silent, eyes blinking).
    Closed,
}

impl Visibility {
    /// Shown whatever the state; such fields are left out of new files.
    pub fn is_any(&self) -> bool {
        *self == Self::Any
    }
}

/// A hop of one part when speech starts: up and back down along a half sine, squashing the
/// picture at the top.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hop {
    /// How high the part goes, in canvas pixels.
    #[serde(default)]
    pub height_px: f32,
    /// How much the picture squashes at the top of the hop: 0 none, 0.5 to half its height.
    #[serde(default)]
    pub squash: f32,
    /// How long the hop lasts.
    #[serde(default = "hop_ms")]
    pub duration_ms: u32,
}

/// Constant turning, in degrees per second; negative turns the other way.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spin {
    #[serde(default)]
    pub deg_per_s: f32,
}

/// Size going up and down along a sine: `amount` of the size (0.05 is five percent) over
/// `period_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Breathe {
    #[serde(default)]
    pub amount: f32,
    #[serde(default = "breath_ms")]
    pub period_ms: u32,
}

/// Fastest spin, in degrees per second: ten turns a second.
pub const MAX_SPIN: f32 = 3600.0;
/// Largest breathing amount, as a share of the size.
pub const MAX_BREATHE: f32 = 0.5;
/// Shortest and longest breath, in milliseconds.
pub const BREATH_MS: std::ops::RangeInclusive<u32> = 100..=60_000;

fn breath_ms() -> u32 {
    3_000
}

/// Longest squash a part may have, so a picture never turns inside out.
pub const MAX_SQUASH: f32 = 0.9;
/// Longest hop, in milliseconds.
pub const MAX_HOP_MS: u32 = 5_000;

fn hop_ms() -> u32 {
    250
}

/// Sine-wave swaying in canvas pixels and cycles per second.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Wobble {
    /// Horizontal amplitude in pixels.
    #[serde(default)]
    pub x_amp: f32,
    /// Horizontal frequency in cycles per second.
    #[serde(default)]
    pub x_freq: f32,
    /// Vertical amplitude in pixels.
    #[serde(default)]
    pub y_amp: f32,
    /// Vertical frequency in cycles per second.
    #[serde(default)]
    pub y_freq: f32,
}

/// Effects applied to the whole avatar. Missing values get friendly defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// Jump when speech starts. `None` turns it off.
    pub bounce_on_talk: Option<Bounce>,
    /// Brightness multiplier while talking, for example 1.15. `None` turns it off.
    pub brighten_on_talk: Option<f32>,
    /// Brightness multiplier while silent, for example 0.6. `None` turns it off.
    pub dim_when_silent: Option<f32>,
    /// Automatic blinking. Only matters when the avatar has closed-eye pictures.
    pub blink: Option<Blink>,
    /// Screaming when the voice is very loud. `None`: the avatar never screams. Not written
    /// when off, so older files stay as they were.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scream: Option<Scream>,
    /// Pixel art: pictures keep sharp square pixels when scaled, instead of being smoothed.
    /// Not written when off.
    #[serde(skip_serializing_if = "is_false")]
    pub pixel_art: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            bounce_on_talk: Some(Bounce {
                height_px: 12.0,
                duration_ms: 250,
                kind: BounceKind::Start,
            }),
            brighten_on_talk: None,
            dim_when_silent: Some(0.6),
            blink: Some(Blink {
                interval_ms: 4000,
                duration_ms: 150,
            }),
            scream: None,
            pixel_art: false,
        }
    }
}

/// Screaming: from this loudness on, the avatar shows its scream pictures or parts and shakes.
/// Loudness comes from sources that measure it, such as the microphone page, on a scale from 0
/// (just loud enough to count as talking) to 1 (as loud as the microphone goes). Other sources
/// never scream.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scream {
    /// Loudness from which the avatar screams, from 0 to 1.
    pub level: f32,
    /// How far the avatar shakes while screaming, in canvas pixels; 0 keeps it still.
    #[serde(default)]
    pub shake_px: f32,
}

/// A jump while talking.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounce {
    /// Jump height in canvas pixels. For [`BounceKind::Loudness`] this is the height at full
    /// loudness.
    pub height_px: f32,
    /// Duration of the whole jump in milliseconds.
    pub duration_ms: u32,
    /// When the avatar jumps. Not written when it is the default, one jump at speech start.
    #[serde(default, skip_serializing_if = "BounceKind::is_start")]
    pub kind: BounceKind,
}

/// When a [`Bounce`] happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BounceKind {
    /// One jump when speech starts.
    #[default]
    Start,
    /// The avatar rises with the voice: higher when louder. Needs a source that reports
    /// loudness, such as the microphone page; with others it jumps once at speech start.
    Loudness,
    /// Jump again and again while talking, one jump every `duration_ms`.
    Rhythm,
}

impl BounceKind {
    /// `true` for the default kind, which is not written to the file.
    pub fn is_start(&self) -> bool {
        *self == Self::Start
    }
}

/// Blink timing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Blink {
    /// Average time between blinks in milliseconds.
    pub interval_ms: u32,
    /// How long the eyes stay closed in milliseconds.
    pub duration_ms: u32,
}

impl Manifest {
    /// Parses and checks `fluxtuber.json`.
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        // Check identity and version first, so a newer file gets a clear "update the program"
        // message instead of a confusing schema error about a field it does not know.
        let raw: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| FormatError::BadManifest(e.to_string()))?;
        let format = raw
            .get("format")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if format != FORMAT_ID {
            return Err(FormatError::WrongFormat(format.to_owned()));
        }
        let version = raw
            .get("format_version")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| FormatError::BadManifest("format_version is missing".into()))?;
        if version == 0 || version > u64::from(FORMAT_VERSION) {
            return Err(FormatError::UnsupportedVersion {
                found: u32::try_from(version).unwrap_or(u32::MAX),
                supported: FORMAT_VERSION,
            });
        }
        let manifest: Manifest =
            serde_json::from_value(raw).map_err(|e| FormatError::BadManifest(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Serialises the manifest as pretty JSON, the way it is stored in the archive.
    pub fn to_json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec_pretty(self).map_err(|e| FormatError::Write(e.to_string()))
    }

    /// Every picture path the manifest refers to.
    pub fn image_paths(&self) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        match &self.avatar {
            AvatarBody::Frames(f) => {
                out.insert(f.idle.as_str());
                out.insert(f.talk.as_str());
                out.extend(f.blink.as_deref());
                out.extend(f.talk_blink.as_deref());
                out.extend(f.muted.as_deref());
                out.extend(f.deafened.as_deref());
                out.extend(f.scream.as_deref());
            }
            AvatarBody::Rig(r) => out.extend(r.parts.iter().filter_map(|p| p.image.as_deref())),
        }
        out.extend(costume_paths(&self.costumes));
        out.extend(expression_paths(&self.expressions));
        out
    }

    /// Checks every rule that serde cannot express.
    pub fn validate(&self) -> Result<()> {
        let bad = |msg: String| Err(FormatError::InvalidValue(msg));
        if self.name.trim().is_empty() {
            return bad("name is empty".into());
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return bad(format!("name is longer than {MAX_NAME_CHARS} characters"));
        }
        let Canvas { width, height } = self.canvas;
        if width == 0 || height == 0 || width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE {
            return bad(format!(
                "canvas {width}x{height} is outside 1..={MAX_CANVAS_SIDE}"
            ));
        }
        if let Some(id) = &self.owner_fluxer_id
            && (id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()))
        {
            return bad("owner_fluxer_id must be a decimal number".into());
        }
        for path in self.image_paths() {
            crate::archive::check_image_name(path)?;
        }
        self.effects.validate()?;
        if let Some(key) = &self.chroma_key {
            key.validate()?;
        }
        if let AvatarBody::Rig(rig) = &self.avatar {
            validate_rig(rig)?;
        }
        validate_costumes(&self.costumes, &self.avatar)?;
        expression::validate(&self.expressions, &self.toggles, &self.avatar)?;
        if let Some(anchors) = &self.anchors {
            anchors.validate(self.canvas)?;
        }
        Ok(())
    }
}

impl Effects {
    fn validate(&self) -> Result<()> {
        let bad = |msg: &str| Err(FormatError::InvalidValue(msg.to_owned()));
        if let Some(b) = self.bounce_on_talk
            && (!(0.0..=1000.0).contains(&b.height_px) || b.duration_ms > 10_000)
        {
            return bad("bounce_on_talk is out of range");
        }
        for factor in [self.brighten_on_talk, self.dim_when_silent]
            .into_iter()
            .flatten()
        {
            if !(0.0..=4.0).contains(&factor) {
                return bad("brightness factors must be between 0 and 4");
            }
        }
        if let Some(b) = self.blink
            && (b.interval_ms < 200 || b.duration_ms == 0 || b.duration_ms >= b.interval_ms)
        {
            return bad("blink timing is out of range");
        }
        if let Some(s) = self.scream
            && (!(0.0..=1.0).contains(&s.level) || !(0.0..=200.0).contains(&s.shake_px))
        {
            return bad("scream level must be 0 to 1 and shake_px 0 to 200");
        }
        Ok(())
    }
}
