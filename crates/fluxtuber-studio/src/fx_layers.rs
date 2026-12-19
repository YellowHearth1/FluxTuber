//! The manual effect editor's model (docs/effects/SPEC.md §9.4): the layer tree of an effect
//! manifest, addressed by paths, with the edits the layer list offers and the spans the
//! timeline draws. Everything works on the manifest JSON, so fields this editor does not know
//! stay as they are.

use serde_json::{Value, json};

/// Children of a throw layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Branch {
    OnHit,
    OnMiss,
}

impl Branch {
    pub fn key(self) -> &'static str {
        match self {
            Self::OnHit => "on_hit",
            Self::OnMiss => "on_miss",
        }
    }
}

/// Where a layer is: a top-level index, and inside a throw a branch and an index there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LayerPath {
    pub top: usize,
    pub child: Option<(Branch, usize)>,
}

impl LayerPath {
    pub fn top(index: usize) -> Self {
        Self {
            top: index,
            child: None,
        }
    }
}

/// The six kinds a new layer can be.
pub const KINDS: [&str; 6] = ["motion", "sprite", "throw", "text", "sound", "costume"];

/// Most layers at one level, as the checker allows.
pub const MAX_LAYERS: usize = 32;

/// One line of the layer list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: LayerPath,
    /// 0 for top-level layers, 1 inside a throw's branch.
    pub depth: u8,
    /// The branch a group heading stands for, with no layer of its own.
    pub heading: Option<Branch>,
    pub kind: String,
    pub label: String,
    pub enabled: bool,
}

fn layers(manifest: &Value) -> &[Value] {
    manifest
        .get("layers")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn kind_of(layer: &Value) -> String {
    layer
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("?")
        .to_owned()
}

fn label_of(layer: &Value) -> String {
    layer
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn row(path: LayerPath, depth: u8, layer: &Value) -> Row {
    Row {
        path,
        depth,
        heading: None,
        kind: kind_of(layer),
        label: label_of(layer),
        enabled: layer.get("enabled").and_then(Value::as_bool) != Some(false),
    }
}

/// The layer list in drawing order: every layer, a throw's branches under it.
pub fn rows(manifest: &Value) -> Vec<Row> {
    let mut out = Vec::new();
    for (top, layer) in layers(manifest).iter().enumerate() {
        out.push(row(LayerPath::top(top), 0, layer));
        if kind_of(layer) != "throw" {
            continue;
        }
        for branch in [Branch::OnHit, Branch::OnMiss] {
            out.push(Row {
                path: LayerPath::top(top),
                depth: 1,
                heading: Some(branch),
                kind: String::new(),
                label: String::new(),
                enabled: true,
            });
            let children = layer
                .get(branch.key())
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            for (i, child) in children.iter().enumerate() {
                let path = LayerPath {
                    top,
                    child: Some((branch, i)),
                };
                out.push(row(path, 2, child));
            }
        }
    }
    out
}

/// The list a layer lives in, and its index there.
fn siblings_mut(manifest: &mut Value, path: LayerPath) -> Option<(&mut Vec<Value>, usize)> {
    let list = manifest.get_mut("layers")?.as_array_mut()?;
    match path.child {
        None => Some((list, path.top)),
        Some((branch, i)) => {
            let parent = list.get_mut(path.top)?.as_object_mut()?;
            let children = parent
                .entry(branch.key())
                .or_insert_with(|| json!([]))
                .as_array_mut()?;
            Some((children, i))
        }
    }
}

/// One layer, to read.
pub fn get(manifest: &Value, path: LayerPath) -> Option<&Value> {
    let top = layers(manifest).get(path.top)?;
    match path.child {
        None => Some(top),
        Some((branch, i)) => top.get(branch.key())?.as_array()?.get(i),
    }
}

/// One layer, to change.
pub fn get_mut(manifest: &mut Value, path: LayerPath) -> Option<&mut Value> {
    let (list, i) = siblings_mut(manifest, path)?;
    list.get_mut(i)
}

fn with_index(path: LayerPath, index: usize) -> LayerPath {
    match path.child {
        None => LayerPath::top(index),
        Some((branch, _)) => LayerPath {
            top: path.top,
            child: Some((branch, index)),
        },
    }
}

/// Moves a layer one place up (`up`) or down among its siblings; returns where it is now.
pub fn shift(manifest: &mut Value, path: LayerPath, up: bool) -> Option<LayerPath> {
    let (list, i) = siblings_mut(manifest, path)?;
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    if j >= list.len() || i >= list.len() {
        return None;
    }
    list.swap(i, j);
    Some(with_index(path, j))
}

/// Switches a layer on or off.
pub fn toggle(manifest: &mut Value, path: LayerPath) {
    if let Some(layer) = get_mut(manifest, path).and_then(Value::as_object_mut) {
        let on = layer.get("enabled").and_then(Value::as_bool) != Some(false);
        if on {
            layer.insert("enabled".into(), json!(false));
        } else {
            layer.remove("enabled");
        }
    }
}

/// Puts a copy right after the layer; returns the copy's path.
pub fn duplicate(manifest: &mut Value, path: LayerPath) -> Option<LayerPath> {
    let (list, i) = siblings_mut(manifest, path)?;
    if list.len() >= MAX_LAYERS {
        return None;
    }
    let copy = list.get(i)?.clone();
    list.insert(i + 1, copy);
    Some(with_index(path, i + 1))
}

/// Removes a layer; returns the layer that is selected afterwards, if any is left there.
pub fn remove(manifest: &mut Value, path: LayerPath) -> Option<LayerPath> {
    let (list, i) = siblings_mut(manifest, path)?;
    if i >= list.len() {
        return None;
    }
    list.remove(i);
    if list.is_empty() {
        return path.child.map(|_| LayerPath::top(path.top));
    }
    Some(with_index(path, i.min(list.len() - 1)))
}

/// A new layer of a kind, with values that pass the checker, ready to change.
pub fn new_layer(kind: &str) -> Value {
    match kind {
        "motion" => json!({
            "kind": "motion", "label": "Рух", "duration_ms": 600, "easing": "ease-in-out",
            "origin": "bottom", "keyframes": [{ "rotate": 0 }, { "offset": 0.5, "rotate": 8 }, { "rotate": 0 }]
        }),
        "sprite" => json!({
            "kind": "sprite", "label": "Картинка", "image": "builtin:star",
            "size": { "of": "height", "value": 0.2 }, "at": { "anchor": "head" },
            "attach": "avatar", "z": "front", "duration_ms": 1200,
            "keyframes": [{ "scale": 0.5, "opacity": 0 }, { "offset": 0.2, "scale": 1, "opacity": 1 }, { "opacity": 0 }]
        }),
        "throw" => json!({
            "kind": "throw", "label": "Кидок", "image": "builtin:tomato",
            "size": { "of": "height", "value": 0.2 }, "count": 1,
            "from": { "kind": "beside", "side": "random" }, "aim": { "anchor": "face" },
            "flight_ms": 500, "arc": 0.3, "hit_chance": 100,
            "projectile_on_hit": { "kind": "squash", "ms": 80 },
            "projectile_on_miss": { "kind": "fly_past" },
            "on_hit": [], "on_miss": []
        }),
        "text" => json!({
            "kind": "text", "label": "Напис", "text": "{viewer}", "style": "bubble",
            "at": { "anchor": "head", "dy": -0.15 }, "duration_ms": 2000
        }),
        "sound" => {
            json!({ "kind": "sound", "label": "Звук", "file": "sounds/sound.ogg", "volume": 0.8 })
        }
        _ => json!({
            "kind": "costume", "label": "Костюм", "duration_ms": 60000,
            "source": { "from": "effect" }, "frames": { "idle": "builtin:puff" }
        }),
    }
}

/// Adds a layer at the end of the top level, or of a throw's branch when `inside` names one.
/// Returns its path.
pub fn add(manifest: &mut Value, kind: &str, inside: Option<(usize, Branch)>) -> Option<LayerPath> {
    let path = match inside {
        None => LayerPath::top(0),
        Some((top, branch)) => LayerPath {
            top,
            child: Some((branch, 0)),
        },
    };
    let (list, _) = siblings_mut(manifest, path)?;
    if list.len() >= MAX_LAYERS {
        return None;
    }
    list.push(new_layer(kind));
    Some(with_index(path, list.len() - 1))
}

/// When a layer starts and how long it runs, in milliseconds, as far as plain numbers say.
/// Random or knob values count as their middle or as 0; the timeline is a sketch, the real
/// timing comes from the overlay.
pub fn span(layer: &Value) -> (f64, f64) {
    let middle = |v: Option<&Value>| -> f64 {
        match v {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::Object(o)) => o
                .get("rand")
                .and_then(Value::as_array)
                .and_then(|r| Some((r.first()?.as_f64()? + r.get(1)?.as_f64()?) / 2.0))
                .unwrap_or(0.0),
            _ => 0.0,
        }
    };
    let start = middle(layer.get("at_ms"));
    let count = middle(layer.get("count")).max(1.0);
    let every = middle(layer.get("every_ms"));
    let length = match kind_of(layer).as_str() {
        "throw" => middle(layer.get("flight_ms")),
        "sound" => 300.0,
        "costume" => middle(layer.get("duration_ms")).max(300.0),
        _ => middle(layer.get("duration_ms")),
    };
    (start, (count - 1.0) * every + length)
}

#[cfg(test)]
mod tests;
