//! Checks an effect manifest against docs/effects/SPEC.md §3, the same rules as the independent
//! Python checker in `tools/effects/check_effects.py`. It works on the parsed JSON so that one
//! pass finds every problem, with the place where it is, instead of stopping at the first one.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Built-in vector shapes the overlay draws (`builtin:<shape>`).
pub const BUILTIN_SHAPES: [&str; 8] = [
    "heart", "tomato", "splat", "hammer", "hand", "puff", "star", "sparkle",
];
/// At most this many layers at the top of an effect.
pub const MAX_LAYERS: usize = 32;
/// At most this many layers inside one `on_hit` or `on_miss`.
pub const MAX_NESTED: usize = 16;
/// Longest one-shot part of an effect.
pub const MAX_ONE_SHOT_MS: f64 = 30_000.0;
/// Longest timed costume (30 minutes).
pub const MAX_COSTUME_MS: f64 = 30.0 * 60.0 * 1000.0;
/// Most overlay elements one effect may have alive at once (SPEC §5).
pub const MAX_NODES: f64 = 48.0;
/// At most this many parameters.
pub const MAX_PARAMS: usize = 8;

/// Named easings; a `cubic-bezier(…)` string is allowed too.
pub const EASINGS: [&str; 5] = ["linear", "ease", "ease-in", "ease-out", "ease-in-out"];
const ANCHORS: [&str; 8] = [
    "center", "head", "face", "body", "feet", "hit_box", "impact", "stage",
];
const KEYFRAME_FIELDS: [(&str, f64, f64); 7] = [
    ("x", -4.0, 4.0),
    ("y", -4.0, 4.0),
    ("rotate", -1440.0, 1440.0),
    ("scale", 0.0, 8.0),
    ("sx", 0.0, 8.0),
    ("sy", 0.0, 8.0),
    ("opacity", 0.0, 1.0),
];

/// One problem found in an effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where in the manifest, like `layers[0].throw.flight_ms`.
    pub at: String,
    /// What is wrong, in English, for logs and the people who write effects by hand.
    pub what: String,
}

/// What a check found.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub problems: Vec<Problem>,
    /// Longest the one-shot part can last, in milliseconds.
    pub one_shot_ms: f64,
    /// Most overlay elements alive at once.
    pub nodes: f64,
    /// Pictures and sounds the effect needs from its own file (`images/…`, `sounds/…`).
    pub media: BTreeSet<String>,
}

#[derive(Clone, Copy)]
struct Allow {
    rand: bool,
    param: bool,
}

const ANY: Allow = Allow {
    rand: true,
    param: true,
};
const PARAM_ONLY: Allow = Allow {
    rand: false,
    param: true,
};
const PLAIN: Allow = Allow {
    rand: false,
    param: false,
};

#[derive(Default)]
struct Checker {
    report: Report,
    /// Declared parameters: kind, default and largest value.
    params: BTreeMap<String, (String, f64, f64)>,
    drawn: BTreeSet<String>,
}

fn is_id(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub(crate) fn is_media(path: &str, folder: &str) -> bool {
    let Some(rest) = path.strip_prefix(folder) else {
        return false;
    };
    (1..=200).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
        && !path.split('/').any(|p| p == ".." || p.is_empty())
}

fn num(v: &Value) -> Option<f64> {
    if v.is_boolean() { None } else { v.as_f64() }
}

/// `cubic-bezier(a,b,c,d)` with `a` and `c` in 0–1.
fn is_bezier(s: &str) -> bool {
    let Some(inner) = s
        .strip_prefix("cubic-bezier(")
        .and_then(|r| r.strip_suffix(')'))
    else {
        return false;
    };
    let parts: Vec<_> = inner.split(',').map(|p| p.parse::<f64>().ok()).collect();
    match parts.as_slice() {
        [Some(a), Some(_), Some(c), Some(_)] => (0.0..=1.0).contains(a) && (0.0..=1.0).contains(c),
        _ => false,
    }
}

fn one_of(v: Option<&Value>, default: &str, allowed: &[&str]) -> bool {
    match v {
        None => allowed.contains(&default),
        Some(v) => v.as_str().is_some_and(|s| allowed.contains(&s)),
    }
}

impl Checker {
    fn err(&mut self, at: &str, what: impl Into<String>) {
        self.report.problems.push(Problem {
            at: at.to_owned(),
            what: what.into(),
        });
    }

    /// Checks a number field and returns its largest possible value (for length sums).
    fn number(&mut self, at: &str, value: Option<&Value>, lo: f64, hi: f64, allow: Allow) -> f64 {
        let Some(value) = value else {
            self.err(at, "a number is required");
            return 0.0;
        };
        if let Some(n) = num(value) {
            if !(lo..=hi).contains(&n) {
                self.err(at, format!("{n} outside {lo}..{hi}"));
            }
            return n;
        }
        if let Some(name) = value.as_str().and_then(|s| s.strip_prefix('$')) {
            if !allow.param {
                self.err(at, "a parameter is not allowed here");
                return 0.0;
            }
            let Some((kind, default, top)) = self.params.get(name).cloned() else {
                self.err(at, format!("undeclared parameter ${name}"));
                return 0.0;
            };
            let scale = if kind == "seconds" && at.ends_with("_ms") {
                1000.0
            } else {
                1.0
            };
            let range = lo..=hi;
            if !range.contains(&(default * scale)) || !range.contains(&(top * scale)) {
                self.err(at, format!("parameter ${name} can leave {lo}..{hi}"));
            }
            return top * scale;
        }
        if let (Some(obj), true) = (value.as_object(), allow.rand) {
            if let Some(pair) = obj.get("rand") {
                let bounds: Vec<f64> = pair
                    .as_array()
                    .map(|a| a.iter().filter_map(num).collect())
                    .unwrap_or_default();
                let whole = pair.as_array().is_some_and(|a| a.len() == 2);
                let [min, max] = match bounds.as_slice() {
                    [min, max] if whole && min <= max => [*min, *max],
                    _ => {
                        self.err(at, "rand needs [min, max] with min <= max");
                        return 0.0;
                    }
                };
                for b in [min, max] {
                    if !(lo..=hi).contains(&b) {
                        self.err(at, format!("rand bound {b} outside {lo}..{hi}"));
                    }
                }
                if let Some(name) = obj.get("as").and_then(Value::as_str) {
                    self.drawn.insert(name.to_owned());
                }
                return max;
            }
            if let Some(name) = obj.get("use") {
                if !name.as_str().is_some_and(|n| self.drawn.contains(n)) {
                    self.err(at, format!("'use' of {name} before its 'as'"));
                }
                if obj.get("mul").is_some_and(|m| num(m).is_none()) {
                    self.err(at, "mul must be a number");
                }
                return 0.0;
            }
        }
        self.err(at, format!("not a number form: {value}"));
        0.0
    }

    fn field(&mut self, obj: &Value, at: &str, key: &str, lo: f64, hi: f64, allow: Allow) -> f64 {
        self.number(&format!("{at}.{key}"), obj.get(key), lo, hi, allow)
    }

    /// Like [`Self::field`], with a default when the field is missing.
    fn field_or(
        &mut self,
        obj: &Value,
        at: &str,
        key: &str,
        default: f64,
        range: (f64, f64),
        allow: Allow,
    ) -> f64 {
        match obj.get(key) {
            None => default,
            Some(v) => self.number(&format!("{at}.{key}"), Some(v), range.0, range.1, allow),
        }
    }

    fn picture(&mut self, at: &str, path: Option<&Value>) {
        match path.and_then(Value::as_str) {
            Some(p) if p.starts_with("builtin:") => {
                if !BUILTIN_SHAPES.contains(&&p[8..]) {
                    self.err(at, format!("unknown built-in shape {p}"));
                }
            }
            Some(p) if is_media(p, "images/") => {
                self.report.media.insert(p.to_owned());
            }
            _ => self.err(
                at,
                format!("bad picture path {}", path.unwrap_or(&Value::Null)),
            ),
        }
    }

    fn easing(&mut self, at: &str, value: Option<&Value>) {
        let s = value.map_or(Some("linear"), Value::as_str).unwrap_or("");
        if !EASINGS.contains(&s) && !is_bezier(s) {
            self.err(at, format!("bad easing {s:?}"));
        }
    }

    fn keyframes(&mut self, at: &str, frames: Option<&Value>) {
        let Some(frames) = frames
            .and_then(Value::as_array)
            .filter(|f| (2..=32).contains(&f.len()))
        else {
            self.err(at, "needs 2..32 keyframes");
            return;
        };
        let mut last = -1.0;
        for (i, kf) in frames.iter().enumerate() {
            let w = format!("{at}[{i}]");
            let Some(obj) = kf.as_object() else {
                self.err(&w, "a keyframe is an object");
                continue;
            };
            if let Some(off) = obj.get("offset") {
                let n = self.number(&format!("{w}.offset"), Some(off), 0.0, 1.0, PLAIN);
                if num(off).is_some() {
                    if n < last {
                        self.err(&w, "offsets must not go back");
                    }
                    last = n;
                }
            }
            for (key, lo, hi) in KEYFRAME_FIELDS {
                if obj.contains_key(key) {
                    self.field(kf, &w, key, lo, hi, ANY);
                }
            }
            let unknown: Vec<_> = obj
                .keys()
                .filter(|k| *k != "offset" && !KEYFRAME_FIELDS.iter().any(|f| f.0 == *k))
                .collect();
            if !unknown.is_empty() {
                self.err(&w, format!("unknown keyframe fields {unknown:?}"));
            }
        }
    }

    fn size(&mut self, at: &str, size: Option<&Value>) {
        let Some(size) = size.filter(|s| one_of(s.get("of"), "", &["height", "width"])) else {
            self.err(at, "size needs of: height|width");
            return;
        };
        self.field(size, at, "value", 0.01, 4.0, ANY);
        for key in ["min_px", "max_px"] {
            if size.get(key).is_some() {
                self.field(size, at, key, 1.0, 4096.0, PARAM_ONLY);
            }
        }
    }

    fn place(&mut self, at: &str, place: &Value, nested: bool) {
        if !place.is_object() {
            self.err(at, "needs an object");
            return;
        }
        match place.get("anchor") {
            Some(a) => {
                let a = a.as_str().unwrap_or("");
                if !ANCHORS.contains(&a) {
                    self.err(at, format!("unknown anchor {a:?}"));
                }
                if a == "impact" && !nested {
                    self.err(at, "'impact' works only inside on_hit/on_miss");
                }
            }
            None if place.get("x").is_none() || place.get("y").is_none() => {
                self.err(at, "needs an anchor or both x and y");
            }
            None => {}
        }
        for (key, lo, hi) in [
            ("x", -2.0, 3.0),
            ("y", -2.0, 3.0),
            ("dx", -2.0, 2.0),
            ("dy", -2.0, 2.0),
            ("dx_self", -4.0, 4.0),
            ("dy_self", -4.0, 4.0),
            ("spread", 0.0, 0.5),
        ] {
            if place.get(key).is_some() {
                self.field(place, at, key, lo, hi, ANY);
            }
        }
    }

    /// Checks one layer; returns (length in ms, peak node count).
    fn layer(&mut self, at: &str, layer: &Value, nested: bool) -> (f64, f64) {
        let kind = layer.get("kind").and_then(Value::as_str).unwrap_or("");
        let start = self.field_or(layer, at, "at_ms", 0.0, (0.0, MAX_ONE_SHOT_MS), ANY);
        if kind == "throw" && nested {
            self.err(at, "a throw can not sit inside on_hit/on_miss");
        }
        if !one_of(layer.get("mirror"), "none", &["none", "flight"]) {
            self.err(at, "mirror is none|flight");
        }
        if layer.get("mirror").and_then(Value::as_str) == Some("flight") && !nested {
            self.err(at, "mirror: flight works only inside on_hit/on_miss");
        }
        let (length, nodes) = match kind {
            "motion" => self.motion(at, layer),
            "costume" => self.costume(at, layer),
            "sprite" => self.sprite(at, layer, nested),
            "throw" => self.throw(at, layer, nested),
            "sound" => self.sound(at, layer),
            "text" => self.text(at, layer, nested),
            other => {
                self.err(at, format!("unknown kind {other:?}"));
                return (0.0, 0.0);
            }
        };
        (start + length, nodes)
    }

    fn motion(&mut self, at: &str, layer: &Value) -> (f64, f64) {
        let duration = self.field(layer, at, "duration_ms", 16.0, MAX_ONE_SHOT_MS, ANY);
        self.easing(&format!("{at}.easing"), layer.get("easing"));
        if !one_of(layer.get("origin"), "bottom", &["bottom", "center", "top"]) {
            self.err(at, "origin is bottom|center|top");
        }
        let repeat = self.field_or(layer, at, "repeat", 1.0, (1.0, 20.0), PARAM_ONLY);
        self.keyframes(&format!("{at}.keyframes"), layer.get("keyframes"));
        (duration * repeat, 0.0)
    }

    fn costume(&mut self, at: &str, layer: &Value) -> (f64, f64) {
        if layer.get("duration_ms").and_then(Value::as_str) != Some("until_stopped") {
            self.field(layer, at, "duration_ms", 500.0, MAX_COSTUME_MS, PARAM_ONLY);
        }
        let empty = Value::Object(serde_json::Map::new());
        let source = layer.get("source").unwrap_or(&empty);
        let origin = source.get("from").and_then(Value::as_str).unwrap_or("");
        if !["avatar", "effect", "parts", "filter"].contains(&origin) {
            self.err(at, "source.from is avatar|effect|parts|filter");
        }
        if origin == "avatar" && !source.get("costume").is_some_and(Value::is_string) {
            self.err(at, "source.costume (name) is required");
        }
        if !one_of(layer.get("fallback"), "skip", &["skip", "effect_frames"]) {
            self.err(at, "fallback is skip|effect_frames");
        }
        let needs_frames = origin == "effect"
            || layer.get("fallback").and_then(Value::as_str) == Some("effect_frames");
        if needs_frames {
            match layer
                .get("frames")
                .and_then(Value::as_object)
                .filter(|f| f.contains_key("idle"))
            {
                None => self.err(at, "frames with at least idle are required"),
                Some(frames) => {
                    for (state, path) in frames {
                        if !["idle", "talk", "blink", "talk_blink"].contains(&state.as_str()) {
                            self.err(at, format!("unknown frame {state:?}"));
                        }
                        self.picture(&format!("{at}.frames.{state}"), Some(path));
                    }
                }
            }
        }
        if origin == "parts"
            && let Some(parts) = source.get("parts").and_then(Value::as_object)
        {
            for (part, path) in parts {
                self.picture(&format!("{at}.parts.{part}"), Some(path));
            }
        }
        if origin == "filter" {
            for (key, lo, hi) in [
                ("hue_deg", -180.0, 180.0),
                ("saturate", 0.0, 4.0),
                ("brightness", 0.0, 4.0),
                ("grayscale", 0.0, 1.0),
                ("invert", 0.0, 1.0),
            ] {
                if source.get(key).is_some() {
                    self.field(source, &format!("{at}.source"), key, lo, hi, PARAM_ONLY);
                }
            }
        }
        if !one_of(layer.get("fit"), "avatar_box", &["avatar_box", "canvas"]) {
            self.err(at, "fit is avatar_box|canvas");
        }
        let cut = serde_json::json!({ "kind": "cut" });
        let transition = layer.get("transition").unwrap_or(&cut);
        let puff = transition.get("kind").and_then(Value::as_str) == Some("puff");
        if !one_of(transition.get("kind"), "", &["cut", "fade", "puff"]) {
            self.err(at, "transition is cut|fade|puff");
        }
        // Only the transition belongs to the one-shot part; the costume itself may last longer.
        let ms = self.field_or(
            transition,
            &format!("{at}.transition"),
            "ms",
            0.0,
            (0.0, 2000.0),
            PARAM_ONLY,
        );
        (ms, if puff { 1.0 } else { 0.0 })
    }

    fn sprite(&mut self, at: &str, layer: &Value, nested: bool) -> (f64, f64) {
        self.picture(&format!("{at}.image"), layer.get("image"));
        let count = self.field_or(layer, at, "count", 1.0, (1.0, 50.0), PARAM_ONLY);
        let every = self.field_or(layer, at, "every_ms", 0.0, (0.0, 5000.0), ANY);
        self.size(&format!("{at}.size"), layer.get("size"));
        match layer.get("at") {
            Some(p) => self.place(&format!("{at}.at"), p, nested),
            None => self.err(&format!("{at}.at"), "needs an object"),
        }
        for (key, allowed) in [
            ("attach", &["avatar", "stage"][..]),
            ("z", &["front", "behind"][..]),
            ("play", &["loop", "restart"][..]),
            ("flip", &["none", "random", "flight"][..]),
            ("units", &["avatar", "self"][..]),
        ] {
            if layer.get(key).is_some() && !one_of(layer.get(key), "", allowed) {
                self.err(at, format!("{key} is one of {allowed:?}"));
            }
        }
        let duration = self.field(layer, at, "duration_ms", 16.0, MAX_ONE_SHOT_MS, ANY);
        for key in ["fade_in_ms", "fade_out_ms"] {
            if layer.get(key).is_some() {
                self.field(layer, at, key, 0.0, 5000.0, ANY);
            }
        }
        if layer.get("easing").is_some() {
            self.easing(&format!("{at}.easing"), layer.get("easing"));
        }
        if layer.get("keyframes").is_some() {
            self.keyframes(&format!("{at}.keyframes"), layer.get("keyframes"));
        }
        ((count - 1.0) * every + duration, count)
    }

    fn throw(&mut self, at: &str, layer: &Value, nested: bool) -> (f64, f64) {
        self.picture(&format!("{at}.image"), layer.get("image"));
        self.size(&format!("{at}.size"), layer.get("size"));
        let count = self.field_or(layer, at, "count", 1.0, (1.0, 20.0), PARAM_ONLY);
        let every = self.field_or(layer, at, "every_ms", 0.0, (0.0, 5000.0), ANY);
        let empty = Value::Object(serde_json::Map::new());
        let from = layer.get("from").unwrap_or(&empty);
        let fat = format!("{at}.from");
        match from.get("kind").and_then(Value::as_str) {
            Some("screen_edge") => {
                let edges = from.get("edges").and_then(Value::as_array);
                let ok = edges.is_some_and(|e| {
                    !e.is_empty()
                        && e.iter()
                            .all(|x| one_of(Some(x), "", &["left", "right", "top", "bottom"]))
                });
                if !ok {
                    self.err(at, "from.edges: some of left, right, top, bottom");
                }
            }
            Some("beside") => {
                if !one_of(from.get("side"), "random", &["random", "left", "right"]) {
                    self.err(at, "from.side is random|left|right");
                }
                self.field_or(from, &fat, "distance", 0.8, (0.0, 4.0), ANY);
                self.field_or(from, &fat, "height", -0.4, (-4.0, 4.0), ANY);
            }
            Some("point") => {
                self.field(from, &fat, "x", -1.0, 2.0, ANY);
                self.field(from, &fat, "y", -1.0, 2.0, ANY);
            }
            _ => self.err(at, "from.kind is screen_edge|beside|point"),
        }
        let face = serde_json::json!({ "anchor": "face" });
        self.place(
            &format!("{at}.aim"),
            layer.get("aim").unwrap_or(&face),
            nested,
        );
        let flight = self.field(layer, at, "flight_ms", 100.0, 5000.0, ANY);
        self.field_or(layer, at, "arc", 0.0, (0.0, 2.0), ANY);
        self.field_or(layer, at, "spin_deg", 0.0, (-1440.0, 1440.0), ANY);
        self.easing(&format!("{at}.easing"), layer.get("easing"));
        self.field_or(layer, at, "hit_chance", 100.0, (0.0, 100.0), PARAM_ONLY);
        fn kind_of<'a>(v: Option<&'a Value>, default: &'static str) -> Option<&'a str> {
            v.map_or(Some(default), |p| p.get("kind").and_then(Value::as_str))
        }
        if !kind_of(layer.get("projectile_on_hit"), "squash")
            .is_some_and(|k| ["squash", "vanish", "stick", "bounce_off"].contains(&k))
        {
            self.err(at, "projectile_on_hit is squash|vanish|stick|bounce_off");
        }
        if !kind_of(layer.get("projectile_on_miss"), "fly_past")
            .is_some_and(|k| ["fly_past", "fall", "land_beside"].contains(&k))
        {
            self.err(at, "projectile_on_miss is fly_past|fall|land_beside");
        }
        let (mut branch_len, mut branch_nodes) = (0.0_f64, 0.0_f64);
        for branch in ["on_hit", "on_miss"] {
            let layers = layer
                .get(branch)
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice);
            if layers.len() > MAX_NESTED {
                self.err(at, format!("{branch}: at most {MAX_NESTED} layers"));
            }
            let (mut longest, mut nodes) = (0.0_f64, 0.0);
            for (i, child) in layers.iter().enumerate() {
                let (len, n) = self.layer(&format!("{at}.{branch}[{i}]"), child, true);
                longest = longest.max(len);
                nodes += n;
            }
            branch_len = branch_len.max(longest);
            branch_nodes = branch_nodes.max(nodes);
        }
        // Worst case: every projectile in the air or its outcome alive at once.
        (
            (count - 1.0) * every + flight + branch_len,
            count * (1.0 + branch_nodes),
        )
    }

    fn sound(&mut self, at: &str, layer: &Value) -> (f64, f64) {
        match layer.get("file").and_then(Value::as_str) {
            Some(p) if is_media(p, "sounds/") => {
                self.report.media.insert(p.to_owned());
            }
            other => self.err(at, format!("bad sound path {other:?}")),
        }
        self.field_or(layer, at, "volume", 1.0, (0.0, 1.0), ANY);
        // Sound length (at most 15 s) is checked from the file; it does not hold the effect open.
        (0.0, 0.0)
    }

    fn text(&mut self, at: &str, layer: &Value, nested: bool) -> (f64, f64) {
        if !local_text_ok(layer.get("text"), 200) {
            self.err(at, "text is 1..200 characters");
        }
        if !one_of(layer.get("style"), "caption", &["caption", "bubble", "big"]) {
            self.err(at, "style is caption|bubble|big");
        }
        let head = serde_json::json!({ "anchor": "head" });
        self.place(
            &format!("{at}.at"),
            layer.get("at").unwrap_or(&head),
            nested,
        );
        (
            self.field(layer, at, "duration_ms", 100.0, MAX_ONE_SHOT_MS, ANY),
            1.0,
        )
    }

    fn params(&mut self, params: Option<&Value>) {
        let params = params
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if params.len() > MAX_PARAMS {
            self.err("params", format!("at most {MAX_PARAMS}"));
        }
        for p in params {
            let key = p.get("key").and_then(Value::as_str).unwrap_or("");
            let kind = p.get("kind").and_then(Value::as_str).unwrap_or("");
            if !is_id(key) || !["percent", "integer", "number", "seconds"].contains(&kind) {
                self.err("params", format!("bad param {p}"));
                continue;
            }
            let (lo, hi) = if kind == "percent" {
                (Some(0.0), Some(100.0))
            } else {
                (p.get("min").and_then(num), p.get("max").and_then(num))
            };
            let default = p.get("default").and_then(num);
            match (lo, hi, default) {
                (Some(lo), Some(hi), Some(d)) if lo <= d && d <= hi => {
                    self.params.insert(key.to_owned(), (kind.to_owned(), d, hi));
                }
                _ => self.err("params", format!("{key}: default must lie in min..max")),
            }
        }
    }

    fn effect(&mut self, data: &Value) {
        if data.get("format").and_then(Value::as_str) != Some(super::FORMAT_ID)
            || data.get("format_version").and_then(Value::as_u64) != Some(super::FORMAT_VERSION)
        {
            self.err("format", "must be fluxtuber-effect version 1");
        }
        if !data.get("id").and_then(Value::as_str).is_some_and(is_id) {
            self.err("id", "1..64 of a-z 0-9 - _");
        }
        if !local_text_ok(data.get("name"), 60) {
            self.err("name", "1..60 characters");
        }
        if data
            .get("author")
            .is_some_and(|a| a.as_str().is_none_or(|a| a.chars().count() > 100))
        {
            self.err("author", "at most 100 characters");
        }
        if data.get("icon").is_some() {
            self.picture("icon", data.get("icon"));
        }
        let queue = serde_json::json!({ "mode": "queue" });
        let stacking = data.get("stacking").unwrap_or(&queue);
        if !one_of(
            stacking.get("mode"),
            "",
            &["queue", "together", "restart", "skip_if_running"],
        ) {
            self.err("stacking", "mode is queue|together|restart|skip_if_running");
        }
        self.field_or(stacking, "stacking", "max_waiting", 5.0, (0.0, 20.0), PLAIN);
        self.field_or(stacking, "stacking", "max_together", 3.0, (1.0, 5.0), PLAIN);
        self.params(data.get("params"));
        let Some(layers) = data
            .get("layers")
            .and_then(Value::as_array)
            .filter(|l| (1..=MAX_LAYERS).contains(&l.len()))
        else {
            self.err("layers", format!("1..{MAX_LAYERS} layers"));
            return;
        };
        let (mut total, mut nodes) = (0.0_f64, 0.0);
        for (i, layer) in layers.iter().enumerate() {
            let (len, n) = self.layer(&format!("layers[{i}]"), layer, false);
            total = total.max(len);
            nodes += n;
        }
        if total > MAX_ONE_SHOT_MS {
            self.err(
                "layers",
                format!("one-shot part lasts {total} ms > {MAX_ONE_SHOT_MS}"),
            );
        }
        if nodes > MAX_NODES {
            self.err(
                "layers",
                format!("peak of {nodes} nodes > overlay budget {MAX_NODES}"),
            );
        }
        self.report.one_shot_ms = total;
        self.report.nodes = nodes;
    }
}

/// A plain string or `{ "uk": …, "en": … }`, each 1..=`max` characters.
fn local_text_ok(v: Option<&Value>, max: usize) -> bool {
    let ok = |s: &Value| {
        s.as_str()
            .is_some_and(|s| (1..=max).contains(&s.chars().count()))
    };
    match v {
        Some(Value::Object(by_lang)) => !by_lang.is_empty() && by_lang.values().all(ok),
        Some(s) => ok(s),
        None => false,
    }
}

/// Checks a parsed effect manifest.
pub fn check(manifest: &Value) -> Report {
    let mut c = Checker::default();
    if manifest.is_object() {
        c.effect(manifest);
    } else {
        c.err("", "the manifest is a JSON object");
    }
    c.report
}
