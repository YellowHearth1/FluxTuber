//! The "Новий ефект" wizard's templates (docs/effects/SPEC.md §9.3): a few plain choices
//! become ordinary effect layers. The file has no preset names, so an effect made here is an
//! ordinary effect file.

use std::collections::BTreeMap;

use fluxtuber_format::ImageKind;
use fluxtuber_format::effect::SoundKind;
use fluxtuber_format::effect::container::{MAX_PICTURE_BYTES, MAX_SOUND_BYTES};
use fluxtuber_format::effect::{self, EffectFile, EffectFileError, read_manifest};
use serde_json::{Value, json};

/// What the effect does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// Something flies at the avatar.
    #[default]
    Throw,
    /// Something appears on or around the avatar.
    Appear,
    /// The avatar itself moves.
    Motion,
    /// Only a sound and a text.
    SoundText,
    /// The avatar puts on one of its own costumes for a while.
    Costume,
}

/// How long a costume stays on, in seconds; 0 means until «Зупинити все».
pub const COSTUME_SECONDS: [u32; 7] = [10, 30, 60, 300, 600, 1800, 0];

/// How a costume comes and goes.
pub const TRANSITIONS: [&str; 3] = ["puff", "fade", "cut"];

/// The picture of a throw or of what appears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// A shape the overlay draws itself.
    Builtin(&'static str),
    /// The streamer's own picture: its file name and bytes.
    File { name: String, bytes: Vec<u8> },
}

/// Shapes the overlay can draw, in the order the wizard offers them.
pub const SHAPES: [&str; 8] = [
    "tomato", "heart", "star", "sparkle", "hammer", "hand", "puff", "splat",
];

/// Where a throw comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    /// Any screen edge.
    #[default]
    Anywhere,
    Left,
    Right,
    Top,
    /// From beside the avatar.
    Beside,
}

/// Where on the avatar something aims or appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Spot {
    Head,
    #[default]
    Face,
    Body,
    /// A random place on the avatar.
    Anywhere,
}

/// What the avatar does when hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reaction {
    #[default]
    Wobble,
    FlyBack,
    Squash,
    Spin,
    Nothing,
}

/// How what appears moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Drift {
    /// Stays where it appeared.
    Stay,
    /// Floats up.
    #[default]
    Rise,
    /// Falls from above.
    Fall,
}

/// The built-in movements the motion card offers.
pub const MOTIONS: [&str; 4] = ["shake", "spin", "jump", "grow"];

/// Every choice of the wizard.
#[derive(Debug, Clone, PartialEq)]
pub struct Choices {
    pub kind: Kind,
    pub picture: Picture,
    pub name: String,
    pub from: Origin,
    pub aim: Spot,
    /// 0–100.
    pub hit_chance: u8,
    /// 1–10.
    pub count: u8,
    pub reaction: Reaction,
    /// Leave a splat where it hit.
    pub splat: bool,
    pub drift: Drift,
    /// One of [`MOTIONS`].
    pub motion: &'static str,
    /// 0.5–2: how far the movement goes compared with the built-in one.
    pub strength: f64,
    /// A sound that plays when the effect starts: its file name and bytes.
    pub sound: Option<(String, Vec<u8>)>,
    /// Or one of FluxTuber's own sounds, by its name in
    /// [`fluxtuber_format::effect::check::BUILTIN_SOUNDS`].
    pub builtin_sound: Option<&'static str>,
    /// 0–1.
    pub volume: f64,
    /// A text above the avatar, with `{viewer}`, `{target}` and `{input}`; empty for none.
    pub text: String,
    /// The costume's name in the avatar files, like `frog`.
    pub costume: String,
    /// One of [`COSTUME_SECONDS`].
    pub costume_seconds: u32,
    /// One of [`TRANSITIONS`].
    pub transition: &'static str,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            kind: Kind::Throw,
            picture: Picture::Builtin("tomato"),
            name: String::new(),
            from: Origin::Anywhere,
            aim: Spot::Face,
            hit_chance: 100,
            count: 1,
            reaction: Reaction::Wobble,
            splat: true,
            drift: Drift::Rise,
            motion: "shake",
            strength: 1.0,
            sound: None,
            builtin_sound: None,
            volume: 0.8,
            text: String::new(),
            costume: String::new(),
            costume_seconds: 60,
            transition: "puff",
        }
    }
}

/// Why the wizard can not make the effect.
#[derive(Debug, Clone, PartialEq)]
pub enum TemplateError {
    NoName,
    NotAPicture,
    TooBig,
    NotASound,
    SoundTooBig,
    /// "Лише звук і напис" with neither.
    NothingToPlay,
    /// A costume effect with no costume name.
    NoCostume,
    File(EffectFileError),
}

impl TemplateError {
    /// The code the window translates (`error-…`).
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoName => "no_name",
            Self::NotAPicture => "not_a_picture",
            Self::TooBig => "too_big",
            Self::NotASound => "not_a_sound",
            Self::SoundTooBig => "sound_too_big",
            Self::NothingToPlay => "nothing_to_play",
            Self::NoCostume => "no_costume",
            Self::File(e) => e.code(),
        }
    }
}

impl std::fmt::Display for TemplateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoName => f.write_str("the effect needs a name"),
            Self::NotAPicture => f.write_str("the picture is not PNG, GIF or WebP"),
            Self::TooBig => write!(f, "the picture is larger than {MAX_PICTURE_BYTES} bytes"),
            Self::NotASound => f.write_str("the sound is not Ogg, MP3 or WAV"),
            Self::SoundTooBig => write!(f, "the sound is larger than {MAX_SOUND_BYTES} bytes"),
            Self::NothingToPlay => f.write_str("the effect needs a sound or a text"),
            Self::NoCostume => f.write_str("the effect needs the costume's name"),
            Self::File(e) => e.fmt(f),
        }
    }
}

impl From<EffectFileError> for TemplateError {
    fn from(e: EffectFileError) -> Self {
        Self::File(e)
    }
}

/// Latin letters for an id made from a Ukrainian name ("Злива помідорів" → "zlyva-pomidoriv").
fn latin(c: char) -> &'static str {
    match c {
        'а' => "a",
        'б' => "b",
        'в' => "v",
        'г' => "h",
        'ґ' => "g",
        'д' => "d",
        'е' => "e",
        'є' => "ie",
        'ж' => "zh",
        'з' => "z",
        'и' => "y",
        'і' => "i",
        'ї' => "i",
        'й' => "i",
        'к' => "k",
        'л' => "l",
        'м' => "m",
        'н' => "n",
        'о' => "o",
        'п' => "p",
        'р' => "r",
        'с' => "s",
        'т' => "t",
        'у' => "u",
        'ф' => "f",
        'х' => "kh",
        'ц' => "ts",
        'ч' => "ch",
        'ш' => "sh",
        'щ' => "shch",
        'ь' => "",
        'ю' => "iu",
        'я' => "ia",
        _ => "-",
    }
}

/// An effect id from a name: lower-case latin letters, digits and dashes, at most 48 long so
/// the server can still add a number.
pub fn id_from_name(name: &str) -> String {
    let mut id = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else {
            id.push_str(latin(c));
        }
    }
    let mut tidy = String::new();
    for part in id.split('-').filter(|p| !p.is_empty()) {
        if !tidy.is_empty() {
            tidy.push('-');
        }
        tidy.push_str(part);
    }
    let mut tidy: String = tidy.chars().take(48).collect();
    while tidy.ends_with('-') {
        tidy.pop();
    }
    if tidy.is_empty() {
        "effect".to_owned()
    } else {
        tidy
    }
}

/// Where the picture lives in the file, and checks that it is one.
fn picture_entry(picture: &Picture) -> Result<(String, Option<Vec<u8>>), TemplateError> {
    match picture {
        Picture::Builtin(shape) => Ok((format!("builtin:{shape}"), None)),
        Picture::File { bytes, .. } => {
            let kind = ImageKind::sniff(bytes).ok_or(TemplateError::NotAPicture)?;
            if bytes.len() > MAX_PICTURE_BYTES {
                return Err(TemplateError::TooBig);
            }
            let ext = match kind {
                ImageKind::Png => "png",
                ImageKind::Gif => "gif",
                ImageKind::Webp => "webp",
            };
            Ok((format!("images/picture.{ext}"), Some(bytes.clone())))
        }
    }
}

fn place(spot: Spot) -> Value {
    match spot {
        Spot::Head => json!({ "anchor": "head" }),
        Spot::Face => json!({ "anchor": "face" }),
        Spot::Body => json!({ "anchor": "body" }),
        Spot::Anywhere => json!({ "x": { "rand": [0.2, 0.8] }, "y": { "rand": [0.15, 0.85] } }),
    }
}

fn origin(from: Origin) -> Value {
    match from {
        Origin::Anywhere => json!({ "kind": "screen_edge", "edges": ["left", "right", "top"] }),
        Origin::Left => json!({ "kind": "screen_edge", "edges": ["left"] }),
        Origin::Right => json!({ "kind": "screen_edge", "edges": ["right"] }),
        Origin::Top => json!({ "kind": "screen_edge", "edges": ["top"] }),
        Origin::Beside => json!({ "kind": "beside", "side": "random" }),
    }
}

fn reaction(reaction: Reaction) -> Option<Value> {
    let (label, ms, frames) = match reaction {
        Reaction::Nothing => return None,
        Reaction::Wobble => (
            "Хитається",
            480,
            json!([{ "rotate": 0 }, { "offset": 0.27, "rotate": 6 }, { "rotate": 0 }]),
        ),
        Reaction::FlyBack => (
            "Відлітає",
            520,
            json!([{ "x": 0, "rotate": 0 }, { "offset": 0.25, "x": 0.08, "rotate": 9 }, { "x": 0, "rotate": 0 }]),
        ),
        Reaction::Squash => (
            "Сплющується",
            420,
            json!([{ "sx": 1, "sy": 1 }, { "offset": 0.3, "sx": 1.2, "sy": 0.75 }, { "sx": 1, "sy": 1 }]),
        ),
        Reaction::Spin => (
            "Крутиться",
            700,
            json!([{ "rotate": 0 }, { "rotate": 360 }]),
        ),
    };
    Some(json!({
        "kind": "motion", "label": label, "duration_ms": ms, "easing": "ease-out",
        "origin": "bottom", "mirror": "flight", "keyframes": frames
    }))
}

fn throw_layers(c: &Choices, image: &str) -> Value {
    let mut on_hit = Vec::new();
    if c.splat {
        on_hit.push(json!({
            "kind": "sprite", "label": "Пляма", "image": "builtin:splat",
            "size": { "of": "height", "value": 0.3, "min_px": 32 },
            "at": { "anchor": "impact" }, "attach": "avatar", "z": "front",
            "duration_ms": 1200, "fade_out_ms": 400,
            "keyframes": [{ "scale": 0.3 }, { "offset": 0.07, "scale": 1 }, { "scale": 1 }]
        }));
    }
    on_hit.extend(reaction(c.reaction));
    json!([{
        "kind": "throw", "label": "Летить", "image": image,
        "size": { "of": "height", "value": 0.22, "min_px": 20 },
        "count": "$count", "every_ms": 300,
        "from": origin(c.from), "aim": place(c.aim),
        "flight_ms": { "rand": [420, 620] }, "arc": { "rand": [0.1, 0.4] },
        "spin_deg": { "rand": [180, 540] }, "easing": "ease-in",
        "hit_chance": "$hit_chance",
        "projectile_on_hit": { "kind": "squash", "ms": 80 },
        "projectile_on_miss": { "kind": "fly_past" },
        "on_hit": on_hit,
        "on_miss": []
    }])
}

fn appear_layers(c: &Choices, image: &str) -> Value {
    let (start, end) = match c.drift {
        Drift::Stay => (0.0, 0.0),
        Drift::Rise => (0.0, -0.3),
        Drift::Fall => (-0.4, 0.0),
    };
    json!([{
        "kind": "sprite", "label": "З'являється", "image": image,
        "count": "$count", "every_ms": 150,
        "size": { "of": "height", "value": 0.2, "min_px": 16 },
        "at": place(c.aim), "attach": "avatar", "z": "front",
        "duration_ms": 1600, "easing": "ease-out",
        "keyframes": [
            { "y": start, "scale": 0.4, "opacity": 0 },
            { "offset": 0.2, "scale": 1, "opacity": 1 },
            { "offset": 0.8, "opacity": 1 },
            { "y": end, "scale": 1, "opacity": 0 }
        ]
    }])
}

/// A built-in movement, its distances times `strength`.
fn motion_layers(c: &Choices) -> Value {
    let mut layers = effect::builtin(c.motion)
        .and_then(|e| e.json.get("layers").cloned())
        .unwrap_or_else(|| json!([]));
    let strength = c.strength.clamp(0.5, 2.0);
    for layer in layers.as_array_mut().into_iter().flatten() {
        for frame in layer
            .get_mut("keyframes")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for (key, value) in frame.as_object_mut().into_iter().flatten() {
                let Some(n) = value.as_f64() else { continue };
                let scaled = match key.as_str() {
                    "x" | "y" | "rotate" => n * strength,
                    // Sizes stretch around 1, so "twice as strong" grows twice as much.
                    "scale" | "sx" | "sy" => 1.0 + (n - 1.0) * strength,
                    _ => continue,
                };
                *value = json!(scaled);
            }
        }
    }
    layers
}

/// Where the sound lives in the file, and checks that it is one.
fn sound_entry(bytes: &[u8]) -> Result<String, TemplateError> {
    let kind = SoundKind::sniff(bytes).ok_or(TemplateError::NotASound)?;
    if bytes.len() > MAX_SOUND_BYTES {
        return Err(TemplateError::SoundTooBig);
    }
    let ext = match kind {
        SoundKind::Ogg => "ogg",
        SoundKind::Mp3 => "mp3",
        SoundKind::Wav => "wav",
    };
    Ok(format!("sounds/sound.{ext}"))
}

/// The name avatar files give the costume, from what was typed: Latin letters, digits and
/// dashes, like `frog`. Empty when nothing usable was typed.
pub fn costume_name(typed: &str) -> String {
    // id_from_name gives a stand-in for names with no letters; a costume needs a real one.
    if !typed.chars().any(char::is_alphanumeric) {
        return String::new();
    }
    let mut name: String = id_from_name(typed).chars().take(32).collect();
    while name.ends_with('-') {
        name.pop();
    }
    name
}

/// The costume layer: the avatar's own costume by name, and the picture (when one was
/// chosen) for avatars that have no such costume.
fn costume_layers(c: &Choices, fallback: Option<&str>) -> Value {
    let duration = if c.costume_seconds == 0 {
        json!("until_stopped")
    } else {
        json!(c.costume_seconds.clamp(1, 1800) * 1000)
    };
    let ms = if c.transition == "cut" { 0 } else { 400 };
    let mut layer = json!({
        "kind": "costume", "label": "Костюм", "duration_ms": duration,
        "source": { "from": "avatar", "costume": costume_name(&c.costume) },
        "fallback": "skip",
        "transition": { "kind": c.transition, "ms": ms },
    });
    if let Some(path) = fallback {
        layer["fallback"] = json!("effect_frames");
        layer["frames"] = json!({ "idle": path });
        layer["fit"] = json!("avatar_box");
    }
    json!([layer])
}

/// The sound and text layers, when chosen.
fn extra_layers(c: &Choices, sound_path: Option<&str>) -> Vec<Value> {
    let mut layers = Vec::new();
    if let Some(path) = sound_path {
        layers.push(json!({
            "kind": "sound", "label": "Звук", "file": path,
            "volume": (c.volume.clamp(0.0, 1.0) * 100.0).round() / 100.0
        }));
    }
    let text: String = c.text.trim().chars().take(200).collect();
    if !text.is_empty() {
        layers.push(json!({
            "kind": "text", "label": "Напис", "text": text, "style": "bubble",
            "at": { "anchor": "head", "dy": -0.15 }, "duration_ms": 2500
        }));
    }
    layers
}

/// The effect the choices describe, ready to send to the server.
pub fn build(c: &Choices) -> Result<EffectFile, TemplateError> {
    let name = c.name.trim();
    if name.is_empty() {
        return Err(TemplateError::NoName);
    }
    let (image, bytes) = match (c.kind, &c.picture) {
        (Kind::Motion | Kind::SoundText, _) | (Kind::Costume, Picture::Builtin(_)) => {
            (String::new(), None)
        }
        (Kind::Throw | Kind::Appear | Kind::Costume, picture) => picture_entry(picture)?,
    };
    if c.kind == Kind::Costume && costume_name(&c.costume).is_empty() {
        return Err(TemplateError::NoCostume);
    }
    let sound = match &c.sound {
        Some((_, sound)) => Some((sound_entry(sound)?, sound.clone())),
        None => None,
    };
    let builtin_sound = c.builtin_sound.map(|s| format!("builtin:{s}"));
    if c.kind == Kind::SoundText
        && sound.is_none()
        && builtin_sound.is_none()
        && c.text.trim().is_empty()
    {
        return Err(TemplateError::NothingToPlay);
    }
    let count = u32::from(c.count.clamp(1, 10));
    let params = match c.kind {
        Kind::Throw => json!([
            { "key": "hit_chance", "kind": "percent", "default": c.hit_chance.min(100),
              "label": { "uk": "Як часто влучає", "en": "How often it hits" } },
            { "key": "count", "kind": "integer", "min": 1, "max": 10, "default": count,
              "label": { "uk": "Скільки штук", "en": "How many" } }
        ]),
        Kind::Appear => json!([
            { "key": "count", "kind": "integer", "min": 1, "max": 10, "default": count,
              "label": { "uk": "Скільки штук", "en": "How many" } }
        ]),
        Kind::Motion | Kind::SoundText | Kind::Costume => json!([]),
    };
    let mut layers = match c.kind {
        Kind::Throw => throw_layers(c, &image),
        Kind::Appear => appear_layers(c, &image),
        Kind::Motion => motion_layers(c),
        Kind::SoundText => json!([]),
        Kind::Costume => costume_layers(c, (!image.is_empty()).then_some(image.as_str())),
    };
    if let Some(list) = layers.as_array_mut() {
        let path = sound
            .as_ref()
            .map(|(p, _)| p.as_str())
            .or(builtin_sound.as_deref());
        list.extend(extra_layers(c, path));
    }
    let icon = if image.is_empty() {
        Value::Null
    } else {
        json!(image)
    };
    let mut manifest = json!({
        "format": effect::FORMAT_ID,
        "format_version": effect::FORMAT_VERSION,
        "id": id_from_name(name),
        "name": name,
        "author": "",
        "caption": true,
        "stacking": { "mode": "queue", "max_waiting": 5 },
        "params": params,
        "layers": layers,
    });
    if !icon.is_null() {
        manifest["icon"] = icon;
    }
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| EffectFileError::Manifest(effect::EffectError::NotJson(e.to_string())))?;
    let mut media = BTreeMap::new();
    if let Some(bytes) = bytes {
        media.insert(image, bytes);
    }
    if let Some((path, sound)) = sound {
        media.insert(path, sound);
    }
    let file = EffectFile {
        manifest: read_manifest(&manifest_bytes).map_err(EffectFileError::from)?,
        manifest_bytes,
        media,
    };
    // Writing checks that every picture the layers name is in the file.
    file.write()?;
    Ok(file)
}

#[cfg(test)]
mod tests;
