#!/usr/bin/env python3
"""Independent checker for FluxTuber effect manifests (effect.json), following SPEC.md §3.

Usage: python3 -I check_effects.py FILE_OR_FOLDER...

Checks structure, ranges, random-number forms, parameter references and the one-shot length,
and prints each effect's peak node count and the media it needs. Exit code 1 on any error.
Media files themselves are not checked here: the server does that when an effect is saved.
"""

import json
import re
import sys
from pathlib import Path

ID_RE = re.compile(r"^[a-z0-9_-]{1,64}$")
MEDIA_RE = re.compile(r"^(images|sounds)/[A-Za-z0-9_./-]{1,200}$")
BUILTIN_SHAPES = {"heart", "tomato", "splat", "hammer", "hand", "puff", "star", "sparkle"}
BUILTIN_SOUNDS = {"splat", "bonk", "boing", "pop", "twinkle", "whoosh"}
EASINGS = {"linear", "ease", "ease-in", "ease-out", "ease-in-out"}
BEZIER_RE = re.compile(r"^cubic-bezier\((-?[0-9.]+),(-?[0-9.]+),(-?[0-9.]+),(-?[0-9.]+)\)$")
ANCHORS = {"center", "head", "face", "body", "feet", "hit_box", "impact", "stage"}
NESTED_ONLY_ANCHORS = {"impact"}
KINDS = {"motion", "costume", "sprite", "throw", "sound", "text"}
PARAM_KINDS = {"percent", "integer", "number", "seconds"}
MAX_LAYERS = 32
MAX_NESTED = 16
MAX_ONE_SHOT_MS = 30_000
MAX_COSTUME_MS = 30 * 60 * 1000
MAX_NODES = 48  # overlay budget, SPEC §5


class Checker:
    def __init__(self, name):
        self.name = name
        self.errors = []
        self.params = {}
        self.media = set()
        self.names_drawn = set()

    def err(self, where, text):
        self.errors.append(f"{self.name}: {where}: {text}")

    # --- numbers -----------------------------------------------------------------------------

    def number(self, where, value, lo, hi, *, allow_rand=True, allow_param=True):
        """Checks a number field and returns its largest possible value (for length sums)."""
        if isinstance(value, bool):
            self.err(where, "boolean where a number is expected")
            return 0
        if isinstance(value, (int, float)):
            if not lo <= value <= hi:
                self.err(where, f"{value} outside {lo}..{hi}")
            return value
        if isinstance(value, str) and value.startswith("$"):
            if not allow_param:
                self.err(where, "parameter not allowed here")
                return 0
            param = self.params.get(value[1:])
            if param is None:
                self.err(where, f"undeclared parameter {value}")
                return 0
            scale = 1000 if param["kind"] == "seconds" and where.endswith("_ms") else 1
            top = param.get("max", 100 if param["kind"] == "percent" else param["default"])
            if not lo <= param["default"] * scale <= hi or not lo <= top * scale <= hi:
                self.err(where, f"parameter {value} can leave {lo}..{hi}")
            return top * scale
        if isinstance(value, dict) and allow_rand:
            if "rand" in value:
                pair = value["rand"]
                ok = isinstance(pair, list) and len(pair) == 2 and all(
                    isinstance(v, (int, float)) and not isinstance(v, bool) for v in pair)
                if not ok or pair[0] > pair[1]:
                    self.err(where, "rand needs [min, max] with min <= max")
                    return 0
                for v in pair:
                    if not lo <= v <= hi:
                        self.err(where, f"rand bound {v} outside {lo}..{hi}")
                if "as" in value:
                    self.names_drawn.add(value["as"])
                return pair[1]
            if "use" in value:
                if value["use"] not in self.names_drawn:
                    self.err(where, f"'use' of {value['use']!r} before its 'as'")
                mul = value.get("mul", 1)
                if not isinstance(mul, (int, float)) or isinstance(mul, bool):
                    self.err(where, "mul must be a number")
                return 0
        self.err(where, f"not a number form: {value!r}")
        return 0

    # --- shared pieces -----------------------------------------------------------------------

    def picture(self, where, path):
        if isinstance(path, str) and path.startswith("builtin:"):
            if path[8:] not in BUILTIN_SHAPES:
                self.err(where, f"unknown built-in shape {path}")
        elif isinstance(path, str) and MEDIA_RE.match(path) and path.startswith("images/") \
                and ".." not in path.split("/"):
            self.media.add(path)
        else:
            self.err(where, f"bad picture path {path!r}")

    def easing(self, where, value):
        if value in EASINGS:
            return
        m = BEZIER_RE.match(value or "")
        if not m or not all(0 <= float(m.group(i)) <= 1 for i in (1, 3)):
            self.err(where, f"bad easing {value!r}")

    def keyframes(self, where, frames):
        if not isinstance(frames, list) or not 2 <= len(frames) <= 32:
            self.err(where, "needs 2..32 keyframes")
            return
        last = -1.0
        for i, kf in enumerate(frames):
            w = f"{where}[{i}]"
            off = kf.get("offset")
            if off is not None:
                self.number(w + ".offset", off, 0, 1, allow_rand=False, allow_param=False)
                if isinstance(off, (int, float)) and off < last:
                    self.err(w, "offsets must not go back")
                last = off if isinstance(off, (int, float)) else last
            for key, lo, hi in (("x", -4, 4), ("y", -4, 4), ("rotate", -1440, 1440),
                                ("scale", 0, 8), ("sx", 0, 8), ("sy", 0, 8), ("opacity", 0, 1)):
                if key in kf:
                    self.number(f"{w}.{key}", kf[key], lo, hi)
            unknown = set(kf) - {"offset", "x", "y", "rotate", "scale", "sx", "sy", "opacity"}
            if unknown:
                self.err(w, f"unknown keyframe fields {sorted(unknown)}")

    def size(self, where, size):
        if not isinstance(size, dict) or size.get("of") not in {"height", "width"}:
            self.err(where, "size needs of: height|width")
            return
        self.number(where + ".value", size.get("value"), 0.01, 4)
        for key in ("min_px", "max_px"):
            if key in size:
                self.number(f"{where}.{key}", size[key], 1, 4096, allow_rand=False)

    def place(self, where, at, nested):
        if not isinstance(at, dict):
            self.err(where, "needs an object")
            return
        anchor = at.get("anchor")
        if anchor is not None:
            if anchor not in ANCHORS:
                self.err(where, f"unknown anchor {anchor!r}")
            if anchor in NESTED_ONLY_ANCHORS and not nested:
                self.err(where, "'impact' works only inside on_hit/on_miss")
        elif "x" not in at or "y" not in at:
            self.err(where, "needs an anchor or both x and y")
        for key, lo, hi in (("x", -2, 3), ("y", -2, 3), ("dx", -2, 2), ("dy", -2, 2),
                            ("dx_self", -4, 4), ("dy_self", -4, 4), ("spread", 0, 0.5)):
            if key in at:
                self.number(f"{where}.{key}", at[key], lo, hi)

    # --- layers ------------------------------------------------------------------------------

    def layer(self, where, layer, nested):
        """Checks one layer; returns (length in ms, peak node count)."""
        kind = layer.get("kind")
        if kind not in KINDS:
            self.err(where, f"unknown kind {kind!r}")
            return 0, 0
        start = self.number(where + ".at_ms", layer.get("at_ms", 0), 0, MAX_ONE_SHOT_MS)
        if kind == "throw" and nested:
            self.err(where, "a throw can not sit inside on_hit/on_miss")
        if layer.get("mirror", "none") not in {"none", "flight"}:
            self.err(where, "mirror is none|flight")
        if layer.get("mirror") == "flight" and not nested:
            self.err(where, "mirror: flight works only inside on_hit/on_miss")
        length, nodes = getattr(self, "layer_" + kind)(where, layer, nested)
        return start + length, nodes

    def layer_motion(self, where, layer, nested):
        duration = self.number(where + ".duration_ms", layer.get("duration_ms"), 16, MAX_ONE_SHOT_MS)
        self.easing(where + ".easing", layer.get("easing", "linear"))
        if layer.get("origin", "bottom") not in {"bottom", "center", "top"}:
            self.err(where, "origin is bottom|center|top")
        repeat = self.number(where + ".repeat", layer.get("repeat", 1), 1, 20, allow_rand=False)
        self.keyframes(where + ".keyframes", layer.get("keyframes"))
        part = layer.get("part")
        if part is not None and not (isinstance(part, str) and part.strip() and len(part) <= 100):
            self.err(where, "part is a part id or name, 1 to 100 characters")
        return duration * repeat, 0

    def layer_costume(self, where, layer, nested):
        duration = layer.get("duration_ms")
        if duration != "until_stopped":
            self.number(where + ".duration_ms", duration, 500, MAX_COSTUME_MS, allow_rand=False)
        source = layer.get("source", {})
        origin = source.get("from")
        frames = layer.get("frames")
        if origin not in {"avatar", "effect", "parts", "filter"}:
            self.err(where, "source.from is avatar|effect|parts|filter")
        if origin == "avatar" and not isinstance(source.get("costume"), str):
            self.err(where, "source.costume (name) is required")
        needs_frames = origin == "effect" or layer.get("fallback") == "effect_frames"
        if layer.get("fallback", "skip") not in {"skip", "effect_frames"}:
            self.err(where, "fallback is skip|effect_frames")
        if needs_frames:
            if not isinstance(frames, dict) or "idle" not in frames:
                self.err(where, "frames with at least idle are required")
            else:
                for state, path in frames.items():
                    if state not in {"idle", "talk", "blink", "talk_blink"}:
                        self.err(where, f"unknown frame {state!r}")
                    self.picture(f"{where}.frames.{state}", path)
        if origin == "parts":
            for part, path in source.get("parts", {}).items():
                self.picture(f"{where}.parts.{part}", path)
        if origin == "filter":
            for key, lo, hi in (("hue_deg", -180, 180), ("saturate", 0, 4), ("brightness", 0, 4),
                                ("grayscale", 0, 1), ("invert", 0, 1)):
                if key in source:
                    self.number(f"{where}.source.{key}", source[key], lo, hi, allow_rand=False)
        if layer.get("fit", "avatar_box") not in {"avatar_box", "canvas"}:
            self.err(where, "fit is avatar_box|canvas")
        transition = layer.get("transition", {"kind": "cut"})
        if transition.get("kind") not in {"cut", "fade", "puff"}:
            self.err(where, "transition is cut|fade|puff")
        ms = self.number(where + ".transition.ms", transition.get("ms", 0), 0, 2000, allow_rand=False)
        # Only the transition belongs to the one-shot part; the costume itself may last longer.
        return ms, 1 if transition.get("kind") == "puff" else 0

    def layer_sprite(self, where, layer, nested):
        self.picture(where + ".image", layer.get("image"))
        count = self.number(where + ".count", layer.get("count", 1), 1, 50, allow_rand=False)
        every = self.number(where + ".every_ms", layer.get("every_ms", 0), 0, 5000)
        self.size(where + ".size", layer.get("size"))
        self.place(where + ".at", layer.get("at"), nested)
        for key, allowed in (("attach", {"avatar", "stage"}), ("z", {"front", "behind"}),
                             ("play", {"loop", "restart"}), ("flip", {"none", "random", "flight"}),
                             ("units", {"avatar", "self"})):
            if key in layer and layer[key] not in allowed:
                self.err(where, f"{key} is one of {sorted(allowed)}")
        duration = self.number(where + ".duration_ms", layer.get("duration_ms"), 16, MAX_ONE_SHOT_MS)
        for key in ("fade_in_ms", "fade_out_ms"):
            if key in layer:
                self.number(f"{where}.{key}", layer[key], 0, 5000)
        if "easing" in layer:
            self.easing(where + ".easing", layer["easing"])
        if "keyframes" in layer:
            self.keyframes(where + ".keyframes", layer["keyframes"])
        return (count - 1) * every + duration, count

    def layer_throw(self, where, layer, nested):
        self.picture(where + ".image", layer.get("image"))
        self.size(where + ".size", layer.get("size"))
        count = self.number(where + ".count", layer.get("count", 1), 1, 20, allow_rand=False)
        every = self.number(where + ".every_ms", layer.get("every_ms", 0), 0, 5000)
        origin = layer.get("from", {})
        kind = origin.get("kind")
        if kind == "screen_edge":
            edges = origin.get("edges", [])
            if not edges or not set(edges) <= {"left", "right", "top", "bottom"}:
                self.err(where, "from.edges: some of left, right, top, bottom")
        elif kind == "beside":
            if origin.get("side", "random") not in {"random", "left", "right"}:
                self.err(where, "from.side is random|left|right")
            self.number(where + ".from.distance", origin.get("distance", 0.8), 0, 4)
            self.number(where + ".from.height", origin.get("height", -0.4), -4, 4)
        elif kind == "point":
            self.number(where + ".from.x", origin.get("x"), -1, 2)
            self.number(where + ".from.y", origin.get("y"), -1, 2)
        else:
            self.err(where, "from.kind is screen_edge|beside|point")
        self.place(where + ".aim", layer.get("aim", {"anchor": "face"}), nested)
        flight = self.number(where + ".flight_ms", layer.get("flight_ms"), 100, 5000)
        self.number(where + ".arc", layer.get("arc", 0), 0, 2)
        self.number(where + ".spin_deg", layer.get("spin_deg", 0), -1440, 1440)
        self.easing(where + ".easing", layer.get("easing", "linear"))
        self.number(where + ".hit_chance", layer.get("hit_chance", 100), 0, 100, allow_rand=False)
        on_hit = layer.get("projectile_on_hit", {"kind": "squash"}).get("kind")
        on_miss = layer.get("projectile_on_miss", {"kind": "fly_past"}).get("kind")
        if on_hit not in {"squash", "vanish", "stick", "bounce_off"}:
            self.err(where, "projectile_on_hit is squash|vanish|stick|bounce_off")
        if on_miss not in {"fly_past", "fall", "land_beside"}:
            self.err(where, "projectile_on_miss is fly_past|fall|land_beside")
        branch_len, branch_nodes = 0, 0
        for branch in ("on_hit", "on_miss"):
            layers = layer.get(branch, [])
            if len(layers) > MAX_NESTED:
                self.err(where, f"{branch}: at most {MAX_NESTED} layers")
            lengths, nodes = [0], 0
            for i, child in enumerate(layers):
                length, n = self.layer(f"{where}.{branch}[{i}]", child, True)
                lengths.append(length)
                nodes += n
            branch_len = max(branch_len, max(lengths))
            branch_nodes = max(branch_nodes, nodes)
        # Worst case: every projectile in the air or its outcome alive at once.
        return (count - 1) * every + flight + branch_len, count * (1 + branch_nodes)

    def layer_sound(self, where, layer, nested):
        path = layer.get("file")
        if isinstance(path, str) and path.startswith("builtin:"):
            if path[8:] not in BUILTIN_SOUNDS:
                self.err(where, f"unknown built-in sound {path}")
        elif not (isinstance(path, str) and MEDIA_RE.match(path) and path.startswith("sounds/")):
            self.err(where, f"bad sound path {path!r}")
        else:
            self.media.add(path)
        self.number(where + ".volume", layer.get("volume", 1), 0, 1)
        # Sound length (at most 15 s) is checked by the server from the file; it does not hold the effect open.
        return 0, 0

    def layer_text(self, where, layer, nested):
        text = layer.get("text")
        texts = text.values() if isinstance(text, dict) else [text]
        for t in texts:
            if not isinstance(t, str) or not 1 <= len(t) <= 200:
                self.err(where, "text is 1..200 characters")
        if layer.get("style", "caption") not in {"caption", "bubble", "big"}:
            self.err(where, "style is caption|bubble|big")
        self.place(where + ".at", layer.get("at", {"anchor": "head"}), nested)
        return self.number(where + ".duration_ms", layer.get("duration_ms"), 100, MAX_ONE_SHOT_MS), 1

    # --- whole file --------------------------------------------------------------------------

    def effect(self, data):
        if data.get("format") != "fluxtuber-effect" or data.get("format_version") != 1:
            self.err("format", "must be fluxtuber-effect version 1")
        if not ID_RE.match(str(data.get("id", ""))):
            self.err("id", "1..64 of a-z 0-9 - _")
        name = data.get("name")
        names = name.values() if isinstance(name, dict) else [name]
        if not all(isinstance(n, str) and 1 <= len(n) <= 60 for n in names):
            self.err("name", "1..60 characters")
        if "icon" in data:
            self.picture("icon", data["icon"])
        stacking = data.get("stacking", {"mode": "queue"})
        if stacking.get("mode") not in {"queue", "together", "restart", "skip_if_running"}:
            self.err("stacking", "mode is queue|together|restart|skip_if_running")
        self.number("stacking.max_waiting", stacking.get("max_waiting", 5), 0, 20, allow_rand=False)
        self.number("stacking.max_together", stacking.get("max_together", 3), 1, 5, allow_rand=False)
        params = data.get("params", [])
        if len(params) > 8:
            self.err("params", "at most 8")
        for p in params:
            if not ID_RE.match(str(p.get("key", ""))) or p.get("kind") not in PARAM_KINDS:
                self.err("params", f"bad param {p!r}")
                continue
            lo, hi = (0, 100) if p["kind"] == "percent" else (p.get("min"), p.get("max"))
            if lo is None or hi is None or not lo <= p.get("default", lo - 1) <= hi:
                self.err("params", f"{p['key']}: default must lie in min..max")
                continue
            self.params[p["key"]] = p
        layers = data.get("layers")
        if not isinstance(layers, list) or not 1 <= len(layers) <= MAX_LAYERS:
            self.err("layers", f"1..{MAX_LAYERS} layers")
            return 0, 0
        total, nodes = 0, 0
        for i, layer in enumerate(layers):
            length, n = self.layer(f"layers[{i}]", layer, False)
            total = max(total, length)
            nodes += n
        if total > MAX_ONE_SHOT_MS:
            self.err("layers", f"one-shot part lasts {total} ms > {MAX_ONE_SHOT_MS}")
        if nodes > MAX_NODES:
            self.err("layers", f"peak of {nodes} nodes > overlay budget {MAX_NODES}")
        return total, nodes


def files(args):
    for arg in args:
        path = Path(arg)
        yield from sorted(path.glob("*.json")) if path.is_dir() else [path]


def main(args):
    failed = False
    for path in files(args):
        checker = Checker(path.name)
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as e:
            print(f"{path.name}: unreadable: {e}")
            failed = True
            continue
        total, nodes = checker.effect(data)
        for line in checker.errors:
            print("ERROR", line)
        failed |= bool(checker.errors)
        media = ", ".join(sorted(checker.media)) or "none"
        print(f"{'ok   ' if not checker.errors else 'FAIL '} {path.name}: {total:.0f} ms, "
              f"peak {nodes} nodes, media: {media}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:] or ["."]))
