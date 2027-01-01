//! The messages of «Розставити частини».

use std::time::Instant;

use fluxtuber_format::Point;
use fluxtuber_format::builder::LayerRole;
#[cfg(doc)]
use fluxtuber_format::manifest::MAX_SQUASH;

use super::{Loaded, LookFlag, Tool, View};
use crate::api::ApiError;

/// «Розставити частини» messages.
#[derive(Debug, Clone)]
pub enum ArrangeMsg {
    /// Open or close it for an avatar.
    Toggle(String),
    Loaded(Result<Box<Loaded>, ApiError>),
    Tool(Tool),
    Look(LookFlag),
    /// Show an expression on the board (`None`: as drawn); only for looking.
    Mood(Option<String>),
    /// The chosen part goes back to its usual place in the shown expression.
    MoodMoveClear,
    /// Switch a toggle on the board; only for looking.
    MoodToggle(String),
    /// What part of the canvas shows.
    View(View),
    /// Zoom in (`true`) or out by one step around the middle.
    ZoomStep(bool),
    WholeView,
    /// Start or stop the live preview.
    Preview,
    /// The live preview talks with the microphone in the program, or with made-up speech.
    Ear(bool),
    /// Time to ask the microphone how loud it is.
    HearTick,
    /// The microphone's loudness and settings.
    Heard(Result<Box<crate::api::LocalMicView>, crate::api::ApiError>),
    /// Show the board as people who see colours differently do.
    Vision(crate::app::Vision),
    /// The clock, while the live preview runs.
    Tick(Instant),
    /// When the chosen part shows.
    Role(LayerRole),
    /// Whether the chosen part sways.
    Sway(bool),
    /// The mouse went down on a layer in the list: it is chosen and may be dragged.
    GrabLayer(String),
    /// The mouse is over this layer in the list.
    OverLayer(String),
    /// The mouse came up over this layer: a dragged layer takes its place.
    DropLayer(String),
    /// The chosen part's name, as typed; typing is one undo step until Enter or another part.
    Rename(String),
    /// How far the chosen part sways sideways and up and down, in canvas pixels.
    SwayX(f32),
    SwayY(f32),
    /// How fast it sways, as a multiple of the usual speed.
    SwaySpeed(f32),
    /// Mirror the chosen part left to right (`true`) or top to bottom.
    Flip(bool, bool),
    /// How see-through the chosen part is, 0 to 1, and how it mixes with the parts under it.
    Opacity(f32),
    Blend(fluxtuber_format::Blend),
    /// The chosen part's tint as `#rrggbb`, or none.
    Tint(Option<String>),
    /// The chosen part's picture goes round the rainbow: once every so many seconds, or never.
    Rainbow(bool),
    RainbowSeconds(f32),
    /// The chosen part's picture is a sprite sheet, or `None` for a single picture.
    Sheet(Option<fluxtuber_format::Sheet>),
    /// The same while a slider of the sheet moves: one undo step for the whole drag.
    SheetSlide(fluxtuber_format::Sheet),
    /// Whether the chosen part keeps turning, and how fast, in degrees per second.
    Spin(bool),
    SpinSpeed(f32),
    /// Whether the chosen part rocks about its pivot, how far each way (degrees) and how long
    /// one rock there and back takes (seconds).
    Rock(bool),
    RockDeg(f32),
    RockPeriod(f32),
    /// Whether the chosen part's picture leans from side to side, how far its top turns
    /// (degrees) and how long one swing takes (seconds).
    Twist(bool),
    TwistDeg(f32),
    TwistPeriod(f32),
    /// Whether the chosen part breathes, by how much of its size and how slowly (seconds).
    Breathe(bool),
    BreatheAmount(f32),
    BreathePeriod(f32),
    /// Whether the chosen part trails behind the avatar's movement, how slowly it catches up
    /// (seconds) and how much it stretches while behind.
    Trail(bool),
    TrailFollow(f32),
    TrailStretch(f32),
    TrailTurn(f32),
    /// How springy a trailing part is (0 to `MAX_DRAG_SPRING`).
    TrailSpring(f32),
    /// The trailing part stays put and only turns and stretches.
    TrailStay(bool),
    /// Which vowel the chosen talking mouth is drawn for; `None` is the plain talking mouth.
    Vowel(Option<fluxtuber_format::Vowel>),
    /// Whether the chosen part hops when speech starts.
    Hop(bool),
    /// Whether the chosen part bends along its length, like a tail or hair.
    Bend(bool),
    /// One of the bend's numbers.
    BendSet(BendKnob, f32),
    /// Whether the chosen part is knocked back when a thrown thing hits the avatar.
    Hit(bool),
    /// How far it is pushed, in canvas pixels.
    HitPush(f32),
    /// How far it turns, in degrees.
    HitTurn(f32),
    /// Whether the chosen part looks where the streamer looks.
    Gaze(bool),
    /// One of the look's numbers.
    GazeSet(LookKnob, f32),
    /// Keep where the part looks inside a circle.
    GazeRound(bool),
    /// Whether the chosen part shows only where its parent's picture is.
    Clip(bool),
    /// Whether the chosen part stays put while the whole avatar jumps.
    Stays(bool),
    /// How high it hops, in canvas pixels.
    HopHeight(f32),
    /// How much its picture squashes at the top of the hop, 0 to [`MAX_SQUASH`].
    HopSquash(f32),
    /// How the whole avatar jumps while talking; `None` turns the jump off.
    Jump(Option<fluxtuber_format::BounceKind>),
    /// How high it jumps, in canvas pixels, and how long one jump lasts, in milliseconds.
    JumpHeight(f32),
    JumpMs(f32),
    /// Whether the avatar screams when the voice is very loud, from what loudness (0 to 1) and
    /// how far it shakes then, in canvas pixels.
    Scream(bool),
    ScreamLevel(f32),
    ScreamShake(f32),
    /// Whether scaled pictures keep sharp square pixels (pixel art).
    PixelArt(bool),
    /// Whether the avatar jumps once when its expression or a toggle changes.
    JumpOnMood(bool),
    /// The whole avatar squashes when it blinks, and by how much (a share of its height).
    SquishOnBlink(bool),
    SquishAmount(f32),
    /// A line round the whole avatar, its colour and how thick it is.
    Outline(bool),
    OutlineColor(&'static str),
    OutlineWidth(f32),
    /// A shadow under the avatar, how far down it falls, how soft it is and how dark.
    Shadow(bool),
    ShadowDown(f32),
    ShadowBlur(f32),
    ShadowOpacity(f32),
    /// A flickering glow round the avatar, its colour, how far it reaches and how much it
    /// flickers.
    Aura(bool),
    AuraColor(&'static str),
    AuraSize(f32),
    AuraFlicker(f32),
    /// The avatar on an old screen: how dark its lines are, how far its colours stand apart
    /// and how bright its rolling band is.
    Screen(bool),
    ScreenLines(f32),
    ScreenSplit(f32),
    ScreenRoll(f32),
    /// The screen is a dark box round the avatar (`true`), or only on its own shape.
    ScreenBox(bool),
    /// Slanted lines across the avatar: on or off, colour, spacing, strength, direction.
    Hatch(bool),
    HatchColor(&'static str),
    HatchSpacing(f32),
    HatchOpacity(f32),
    HatchRising(bool),
    /// Moves the chosen part by this many canvas pixels (arrow keys).
    Nudge(f32, f32),
    /// The mouse on the canvas, in canvas pixels.
    Press(Point),
    Drag(Point),
    Release,
    /// The chosen part's own turn, in degrees.
    Angle(f32),
    /// The chosen part's own size.
    Scale(f32),
    SlideEnd,
    /// One step up or down among the layers.
    Restack(bool),
    /// No turn and the picture's own size for the chosen part.
    Straighten,
    Undo,
    Redo,
    Save,
    /// Choose another picture file for the chosen part.
    ChoosePicture,
    /// The file the person chose, or `None` when they closed the window.
    PictureChosen(Option<std::path::PathBuf>),
    PictureRead(Result<Vec<u8>, ApiError>),
}

/// The numbers of a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookKnob {
    /// How far it moves sideways, in canvas pixels.
    X,
    /// How far it moves up or down, in canvas pixels.
    Y,
    /// How far it turns, in degrees.
    Turn,
    /// How far it turns as the point goes down, in degrees.
    Tilt,
}

/// The numbers of a bend the editor offers; the file can set a few more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BendKnob {
    /// How quickly it swings back.
    Stiffness,
    /// How quickly the swinging dies down.
    Damping,
    /// How much it sags.
    Gravity,
    /// How far it wags either way, in degrees; 0 does not wag.
    WagDeg,
    /// How long one wag lasts, in milliseconds.
    WagMs,
}
