//! `effects`: what the whole avatar does, such as jumping, dimming, blinking and screaming
//! (docs/FORMAT.md). Missing values get friendly defaults.

use serde::{Deserialize, Serialize};

use super::is_false;
use crate::error::{FormatError, Result};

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
    /// Jumps once when the expression or a toggle changes, as high and as long as
    /// `bounce_on_talk` (or a small usual jump when that is off). Not written when off.
    #[serde(skip_serializing_if = "is_false")]
    pub bounce_on_mood: bool,
    /// The whole avatar squashes when it blinks and springs back: this share of its height
    /// (0.1 is ten percent, up to [`MAX_SQUISH`]). `None` or not written: it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squish_on_blink: Option<f32>,
    /// A light shining on the avatar; an expression can bring its own or turn it off. Not
    /// written when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<super::Light>,
    /// A line drawn round the whole avatar, like a sticker's edge. Not written when there is
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    /// A soft shadow under the whole avatar, so it stands out from a busy game. Not written
    /// when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    /// A glow round the whole avatar that flickers softly, like an aura. Not written when there
    /// is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aura: Option<Aura>,
    /// The avatar on an old screen: a dark rectangle with lines across, colours a little apart
    /// and a light band rolling down. Not written when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<Screen>,
    /// Slanted lines across the avatar's own shape, as if drawn by hatching. Not written when
    /// there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatch: Option<Hatch>,
}

/// Slanted lines across the whole avatar's own shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hatch {
    /// The lines' colour, `#rrggbb`.
    #[serde(default = "black")]
    pub color: String,
    /// How far apart the lines are, in canvas pixels.
    #[serde(default = "hatch_px")]
    pub spacing_px: f32,
    /// How strong they are, 0 to 1.
    #[serde(default = "hatch_opacity")]
    pub opacity: f32,
    /// The lines rise to the right (`/`) instead of falling (`\`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rising: bool,
}

/// How far apart hatching lines may be, in canvas pixels.
pub const HATCH_PX: std::ops::RangeInclusive<f32> = 3.0..=200.0;

impl Hatch {
    pub fn is_valid(&self) -> bool {
        HATCH_PX.contains(&self.spacing_px)
            && (0.0..=1.0).contains(&self.opacity)
            && super::parse_tint(&self.color).is_some()
    }
}

fn hatch_px() -> f32 {
    12.0
}

fn hatch_opacity() -> f32 {
    0.5
}

/// The whole avatar shown on an old screen, filling its canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    /// The screen's own colour behind the avatar, `#rrggbb`; `null` for no screen round it,
    /// so only the avatar itself gets the lines and the colours apart.
    #[serde(default = "screen_dark")]
    pub background: Option<String>,
    /// How dark the lines across it are, 0 (none) to 1.
    #[serde(default = "screen_lines")]
    pub lines: f32,
    /// How far red and green stand apart from blue, in canvas pixels.
    #[serde(default = "screen_split")]
    pub split_px: f32,
    /// How bright the band rolling down is, 0 (none) to 1.
    #[serde(default = "screen_roll")]
    pub roll: f32,
}

/// How far a screen's colours may stand apart, in canvas pixels.
pub const SCREEN_SPLIT_PX: f32 = 30.0;
/// The dark box a new old screen stands in.
pub const SCREEN_DARK: &str = "#101418";

impl Screen {
    pub fn is_valid(&self) -> bool {
        (0.0..=1.0).contains(&self.lines)
            && (0.0..=1.0).contains(&self.roll)
            && (0.0..=SCREEN_SPLIT_PX).contains(&self.split_px)
            && self
                .background
                .as_deref()
                .is_none_or(|c| super::parse_tint(c).is_some())
    }
}

#[allow(clippy::unnecessary_wraps)] // serde's `default` wants the field's own type.
fn screen_dark() -> Option<String> {
    Some(SCREEN_DARK.into())
}

fn screen_lines() -> f32 {
    0.4
}

fn screen_split() -> f32 {
    2.0
}

fn screen_roll() -> f32 {
    0.3
}

/// A soft glow round the whole avatar, in one colour, that flickers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aura {
    /// Its colour, `#rrggbb`.
    #[serde(default = "white")]
    pub color: String,
    /// How far it reaches from the avatar's edge, in canvas pixels.
    #[serde(default = "aura_px")]
    pub size_px: f32,
    /// How much it flickers, 0 (a steady glow) to 1.
    #[serde(default = "aura_flicker")]
    pub flicker: f32,
}

/// How far an aura may reach, in canvas pixels.
pub const AURA_PX: std::ops::RangeInclusive<f32> = 1.0..=200.0;

impl Aura {
    pub fn is_valid(&self) -> bool {
        AURA_PX.contains(&self.size_px)
            && (0.0..=1.0).contains(&self.flicker)
            && super::parse_tint(&self.color).is_some()
    }
}

fn aura_px() -> f32 {
    16.0
}

fn aura_flicker() -> f32 {
    0.5
}

/// A shadow under the whole avatar, as the avatar's own shape, moved and blurred.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    /// Its colour, `#rrggbb`.
    #[serde(default = "black")]
    pub color: String,
    /// How far it is moved right and down, in canvas pixels.
    #[serde(default)]
    pub x_px: f32,
    #[serde(default = "shadow_down")]
    pub y_px: f32,
    /// How soft its edge is, in canvas pixels (0: sharp).
    #[serde(default = "shadow_blur")]
    pub blur_px: f32,
    /// How dark it is, 0 to 1.
    #[serde(default = "shadow_opacity")]
    pub opacity: f32,
}

/// Furthest a shadow is moved either way, and softest edge, in canvas pixels.
pub const SHADOW_SHIFT_PX: f32 = 500.0;
pub const SHADOW_BLUR_PX: f32 = 200.0;

impl Shadow {
    pub fn is_valid(&self) -> bool {
        let shift = -SHADOW_SHIFT_PX..=SHADOW_SHIFT_PX;
        shift.contains(&self.x_px)
            && shift.contains(&self.y_px)
            && (0.0..=SHADOW_BLUR_PX).contains(&self.blur_px)
            && (0.0..=1.0).contains(&self.opacity)
            && super::parse_tint(&self.color).is_some()
    }
}

fn black() -> String {
    "#000000".into()
}

fn shadow_down() -> f32 {
    8.0
}

fn shadow_blur() -> f32 {
    12.0
}

fn shadow_opacity() -> f32 {
    0.5
}

/// A line round the whole avatar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    /// Its colour, `#rrggbb`.
    #[serde(default = "white")]
    pub color: String,
    /// How thick it is, in canvas pixels.
    #[serde(default = "outline_px")]
    pub width_px: f32,
}

/// Thinnest and thickest outline, in canvas pixels.
pub const OUTLINE_PX: std::ops::RangeInclusive<f32> = 0.5..=50.0;

fn white() -> String {
    "#ffffff".into()
}

fn outline_px() -> f32 {
    4.0
}

/// Strongest squish on a blink, as a share of the avatar's height.
pub const MAX_SQUISH: f32 = 0.5;

impl Default for Effects {
    fn default() -> Self {
        Self {
            bounce_on_talk: Some(Bounce {
                height_px: 12.0,
                duration_ms: 250,
                kind: BounceKind::Start,
                shift_px: 0.0,
                turn_deg: 0.0,
                grow: 0.0,
            }),
            brighten_on_talk: None,
            dim_when_silent: Some(0.6),
            blink: Some(Blink {
                interval_ms: 4000,
                duration_ms: 150,
            }),
            scream: None,
            pixel_art: false,
            bounce_on_mood: false,
            squish_on_blink: None,
            light: None,
            outline: None,
            shadow: None,
            aura: None,
            screen: None,
            hatch: None,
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
    /// How far the avatar also moves sideways at the top of the jump, in canvas pixels;
    /// negative moves it left. Older readers ignore it, as they do the next two.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shift_px: f32,
    /// How far it turns at the top of the jump, in degrees (−90 to 90), round the middle of
    /// its bottom edge.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn_deg: f32,
    /// How much bigger it grows at the top of the jump, as a share of its size (−0.9 to 2);
    /// negative makes it smaller.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub grow: f32,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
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

impl Effects {
    pub(super) fn validate(&self) -> Result<()> {
        let bad = |msg: &str| Err(FormatError::InvalidValue(msg.to_owned()));
        if self.light.as_ref().is_some_and(|l| !l.is_valid()) {
            return bad("the light is out of range or its colour is not #rrggbb");
        }
        if self.outline.as_ref().is_some_and(|o| {
            !o.width_px.is_finite()
                || !OUTLINE_PX.contains(&o.width_px)
                || super::parse_tint(&o.color).is_none()
        }) {
            return bad("the outline is 0.5 to 50 pixels thick and its colour is #rrggbb");
        }
        if self.hatch.as_ref().is_some_and(|h| !h.is_valid()) {
            return bad(
                "hatching lines are 3 to 200 pixels apart, 0 to 1 strong and their colour is \
                 #rrggbb",
            );
        }
        if self.screen.as_ref().is_some_and(|s| !s.is_valid()) {
            return bad(
                "the screen's lines and band are 0 to 1, its colours stand at most 30 pixels \
                 apart and its colour is #rrggbb",
            );
        }
        if self.aura.as_ref().is_some_and(|a| !a.is_valid()) {
            return bad(
                "the aura reaches 1 to 200 pixels, flickers 0 to 1 and its colour is #rrggbb",
            );
        }
        if self.shadow.as_ref().is_some_and(|s| !s.is_valid()) {
            return bad(
                "the shadow moves at most 500 pixels, blurs at most 200, its darkness is 0 to 1 \
                 and its colour is #rrggbb",
            );
        }
        if let Some(b) = self.bounce_on_talk
            && (!(0.0..=1000.0).contains(&b.height_px)
                || b.duration_ms > 10_000
                || !(-1000.0..=1000.0).contains(&b.shift_px)
                || !(-90.0..=90.0).contains(&b.turn_deg)
                || !(-0.9..=2.0).contains(&b.grow))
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
        if self
            .squish_on_blink
            .is_some_and(|s| !(s > 0.0 && s <= MAX_SQUISH))
        {
            return bad("squish_on_blink must be above 0 and at most 0.5");
        }
        Ok(())
    }
}
