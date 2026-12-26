//! The checks of each layer kind (SPEC §3.3): motion, costume, sprite, throw, sound and text.

use serde_json::Value;

use super::*;

impl Checker {
    /// Checks one layer; returns (length in ms, peak node count).
    pub(super) fn layer(&mut self, at: &str, layer: &Value, nested: bool) -> (f64, f64) {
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
        // Moves only one rig part's picture, named by id or name, instead of the whole avatar.
        if let Some(part) = layer.get("part")
            && !part.as_str().is_some_and(|p| {
                !p.trim().is_empty() && p.chars().count() <= crate::manifest::MAX_NAME_CHARS
            })
        {
            self.err(at, "part is a part id or name, 1 to 100 characters");
        }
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
            Some(p) if p.starts_with("builtin:") => {
                if !super::BUILTIN_SOUNDS.contains(&&p[8..]) {
                    self.err(at, format!("unknown built-in sound {p}"));
                }
            }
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
}
