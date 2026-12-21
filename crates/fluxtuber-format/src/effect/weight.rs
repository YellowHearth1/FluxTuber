//! How heavy an effect is for the OBS browser source (SPEC §7): how many pictures it shows at
//! once at most, how many animated pixels the browser keeps decoded, and whether it recolours
//! the avatar. The studio shows the answer next to every effect, so a streamer learns that a
//! huge GIF is the problem before a stream, not during one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::picture_size::{PictureSize, picture_size};
use super::{EffectManifest, Param};

/// At most this many live pictures at the peak keep an effect light.
pub const LIGHT_NODES: u32 = 12;
/// Above this many live pictures an effect is heavy.
pub const MEDIUM_NODES: u32 = 32;
/// Decoded animated pixels, in millions, that keep an effect light.
pub const LIGHT_MEGAPIXELS: f64 = 16.0;
/// Above this many decoded animated megapixels an effect is heavy.
pub const MEDIUM_MEGAPIXELS: f64 = 40.0;

/// The three steps the studio shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Light,
    Medium,
    Heavy,
}

/// What makes a medium or heavy effect so, for the hint next to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Heaviest {
    /// The animated picture with the most decoded pixels.
    Picture {
        path: String,
        width: u32,
        height: u32,
        frames: u32,
    },
    /// The top-level layer that shows the most pictures at once.
    Layer {
        index: usize,
        label: String,
        nodes: u32,
    },
    /// A costume that recolours the whole avatar.
    Filter { index: usize, label: String },
}

/// The weight of one effect and the numbers behind it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightReport {
    pub weight: Weight,
    /// Pictures and texts alive at the peak, counted as if every layer overlapped.
    pub nodes: u32,
    /// Decoded animated pixels, in millions, rounded to one decimal.
    pub megapixels: f64,
    pub filter: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heaviest: Option<Heaviest>,
}

/// Weighs an effect with its pictures (`media` by path; built-in shapes weigh nothing).
pub fn weigh(effect: &EffectManifest, media: &BTreeMap<String, Vec<u8>>) -> WeightReport {
    weigh_json(&effect.json, &effect.params, media)
}

/// The same for a manifest still being edited, which need not pass every check yet.
pub fn weigh_json(
    json: &Value,
    params: &[Param],
    media: &BTreeMap<String, Vec<u8>>,
) -> WeightReport {
    let layers: &[Value] = json
        .get("layers")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let per_layer: Vec<u32> = layers.iter().map(|layer| nodes(layer, params)).collect();
    let total: u32 = per_layer.iter().fold(0, |sum, n| sum.saturating_add(*n));
    let filter_at = layers.iter().position(has_filter);
    let pictures = animated_pictures(json, media);
    // A fold from +0.0: an empty `sum()` of floats is −0.0, which would show as "-0".
    let megapixels = pictures
        .iter()
        .fold(0.0, |all, (_, s)| all + s.decoded_megapixels());
    let weight = if total > MEDIUM_NODES || megapixels > MEDIUM_MEGAPIXELS {
        Weight::Heavy
    } else if total > LIGHT_NODES || megapixels > LIGHT_MEGAPIXELS || filter_at.is_some() {
        Weight::Medium
    } else {
        Weight::Light
    };
    let label = |index: usize| {
        layers[index]
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let heaviest = if weight == Weight::Light {
        None
    } else if megapixels > LIGHT_MEGAPIXELS {
        pictures
            .iter()
            .max_by(|a, b| {
                a.1.decoded_megapixels()
                    .total_cmp(&b.1.decoded_megapixels())
            })
            .map(|(path, size)| Heaviest::Picture {
                path: path.clone(),
                width: size.width,
                height: size.height,
                frames: size.frames,
            })
    } else if total > LIGHT_NODES {
        per_layer
            .iter()
            .enumerate()
            .max_by_key(|(_, n)| **n)
            .map(|(index, n)| Heaviest::Layer {
                index,
                label: label(index),
                nodes: *n,
            })
    } else {
        filter_at.map(|index| Heaviest::Filter {
            index,
            label: label(index),
        })
    };
    WeightReport {
        weight,
        nodes: total,
        megapixels: (megapixels * 10.0).round() / 10.0,
        filter: filter_at.is_some(),
        heaviest,
    }
}

fn enabled(layer: &Value) -> bool {
    layer.get("enabled").and_then(Value::as_bool) != Some(false)
}

/// The largest value a count may take: a number, the top of a `rand` range or of a parameter.
fn upper(value: Option<&Value>, params: &[Param]) -> u32 {
    let top = match value {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s
            .strip_prefix('$')
            .and_then(|key| params.iter().find(|p| p.key == key))
            .map(|p| p.range().1),
        Some(Value::Object(o)) => o
            .get("rand")
            .and_then(Value::as_array)
            .and_then(|r| r.get(1))
            .and_then(Value::as_f64),
        _ => None,
    };
    // Counts are checked to stay within 50, so the cast can not lose anything that matters.
    top.map_or(1, |t| t.clamp(1.0, 1000.0).round() as u32)
}

/// Pictures and texts one layer keeps alive at its peak.
fn nodes(layer: &Value, params: &[Param]) -> u32 {
    if !enabled(layer) {
        return 0;
    }
    let branch = |name: &str| -> u32 {
        layer
            .get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|child| nodes(child, params))
            .fold(0, u32::saturating_add)
    };
    match layer.get("kind").and_then(Value::as_str) {
        Some("sprite") => upper(layer.get("count"), params),
        Some("text") => 1,
        Some("costume") => {
            let puff = layer.pointer("/transition/kind").and_then(Value::as_str) == Some("puff");
            1 + u32::from(puff)
        }
        Some("throw") => {
            let each = 1 + branch("on_hit").max(branch("on_miss"));
            upper(layer.get("count"), params).saturating_mul(each)
        }
        _ => 0,
    }
}

/// Whether a layer, or a layer inside its `on_hit` or `on_miss`, recolours the avatar.
fn has_filter(layer: &Value) -> bool {
    if !enabled(layer) {
        return false;
    }
    let own = layer.get("kind").and_then(Value::as_str) == Some("costume")
        && layer.pointer("/source/from").and_then(Value::as_str) == Some("filter");
    own || ["on_hit", "on_miss"].into_iter().any(|branch| {
        layer
            .get(branch)
            .and_then(Value::as_array)
            .is_some_and(|children| children.iter().any(has_filter))
    })
}

/// Every animated picture the manifest names, once each, with its size.
fn animated_pictures(
    json: &Value,
    media: &BTreeMap<String, Vec<u8>>,
) -> Vec<(String, PictureSize)> {
    let mut named = BTreeSet::new();
    collect_pictures(json, &mut named);
    named
        .into_iter()
        .filter_map(|path| {
            let size = picture_size(media.get(path)?)?;
            (size.frames > 1).then(|| (path.to_owned(), size))
        })
        .collect()
}

fn collect_pictures<'a>(value: &'a Value, into: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(s) if s.starts_with("images/") => {
            into.insert(s);
        }
        Value::Array(items) => items.iter().for_each(|v| collect_pictures(v, into)),
        Value::Object(map) => map.values().for_each(|v| collect_pictures(v, into)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "weight_tests.rs"]
mod tests;
