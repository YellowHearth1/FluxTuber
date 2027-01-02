// The pure half of the effect player (docs/effects/SPEC.md): it turns an effect file into a
// plan of timed actions (which animation, where, how long) without touching the page, so it
// can be tested in Node. effects.js carries the plan out with the Web Animations API.
"use strict";

const ftFxCore = (() => {
  // mulberry32, the same generator the server uses for hits (SPEC §6.1).
  function prng(seed) {
    let state = seed >>> 0;
    return () => {
      state = (state + 0x6d2b79f5) >>> 0;
      let t = state;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  // Anchors inside the drawn box, as fractions of it from the top-left (SPEC §4).
  const ANCHORS = { center: [0.5, 0.5], head: [0.5, 0.18], face: [0.5, 0.3], body: [0.5, 0.6], feet: [0.5, 0.95], hit_box: null };
  // Width over height of the built-in shapes (their SVG view boxes).
  const SHAPE_ASPECT = { heart: 1, tomato: 1, splat: 1, hammer: 1, hand: 1 / 0.66, puff: 1, star: 1, sparkle: 1 };
  const MAX_TEXT = 200;

  // Turns the number forms of SPEC §3.4 into numbers. One resolver per effect play; `fresh()`
  // starts a new sprite or projectile instance, which gets its own named draws.
  function resolver(effect, overrides, rand) {
    const params = {};
    for (const p of effect.params || []) {
      const [lo, hi] = p.kind === "percent" ? [0, 100] : [p.min ?? p.default, p.max ?? p.default];
      const wanted = Number(overrides && overrides[p.key]);
      params[p.key] = { kind: p.kind, value: Number.isFinite(wanted) ? Math.min(hi, Math.max(lo, wanted)) : p.default };
    }
    let drawn = {};
    function num(value, field = "") {
      if (typeof value === "number") return value;
      if (typeof value === "string" && value.startsWith("$")) {
        const p = params[value.slice(1)];
        if (!p) return 0;
        return p.kind === "seconds" && field.endsWith("_ms") ? p.value * 1000 : p.value;
      }
      if (value && Array.isArray(value.rand)) {
        const [a, b] = value.rand;
        const n = a + (b - a) * rand();
        if (value.as) drawn[value.as] = n;
        return n;
      }
      if (value && typeof value.use === "string") return (drawn[value.use] ?? 0) * (value.mul ?? 1);
      return 0;
    }
    num.fresh = () => { drawn = {}; };
    return num;
  }

  function fill(text, words) {
    const pick = typeof text === "string" ? text : text[words.lang] || text.en || Object.values(text)[0] || "";
    const out = pick.replace(/\{(viewer|target|input)\}/g, (_, k) => String(words[k] || "").slice(0, k === "input" ? 60 : 100));
    // Control characters are dropped, as in the overlay's name tags.
    return [...out.replace(/[\u0000-\u001f\u007f]/g, "")].slice(0, MAX_TEXT).join("");
  }

  // A point in avatar-box pixels for `at` (SPEC §3.3 sprite.at).
  function point(at, box, num, impact, size) {
    let fx = 0.5, fy = 0.5;
    if (at.x !== undefined && at.y !== undefined) {
      fx = num(at.x); fy = num(at.y);
    } else if (at.anchor === "impact" && impact) {
      return shift({ x: impact.x, y: impact.y }, at, box, num, size);
    } else if (at.anchor === "hit_box") {
      fx = box.drawn.x + box.drawn.w * box.rand(); fy = box.drawn.y + box.drawn.h * box.rand();
      return shift({ x: fx * box.w, y: fy * box.h }, at, box, num, size);
    } else if (box.anchors && box.anchors[at.anchor]) {
      // The avatar's own point (its file's `anchors`), as a fraction of the avatar box.
      fx = box.anchors[at.anchor].x; fy = box.anchors[at.anchor].y;
    } else if (ANCHORS[at.anchor]) {
      const [ax, ay] = ANCHORS[at.anchor];
      fx = box.drawn.x + box.drawn.w * ax; fy = box.drawn.y + box.drawn.h * ay;
    }
    return shift({ x: fx * box.w, y: fy * box.h }, at, box, num, size);
  }

  function shift(p, at, box, num, size) {
    const sw = size ? size.w : 0, sh = size ? size.h : 0;
    return {
      x: p.x + num(at.dx ?? 0) * box.w + num(at.dx_self ?? 0) * sw,
      y: p.y + num(at.dy ?? 0) * box.h + num(at.dy_self ?? 0) * sh,
    };
  }

  // Pixel size of a picture from `size` (SPEC §3.3 sprite.size) and its aspect.
  function sized(size, box, aspect, num) {
    const base = size.of === "width" ? box.w : box.h;
    let px = num(size.value) * base;
    if (size.min_px !== undefined) px = Math.max(px, num(size.min_px));
    if (size.max_px !== undefined) px = Math.min(px, num(size.max_px));
    return size.of === "width" ? { w: px, h: px / aspect } : { w: px * aspect, h: px };
  }

  function aspectOf(image, ctx) {
    if (typeof image === "string" && image.startsWith("builtin:")) return SHAPE_ASPECT[image.slice(8)] || 1;
    return (ctx.aspect && ctx.aspect(image)) || 1;
  }

  // CSS keyframes from effect keyframes. `unit(axis, value)` gives the CSS length of x or y.
  function cssKeyframes(frames, num, unit, flip) {
    return frames.map((kf) => {
      const out = {};
      if (kf.offset !== undefined) out.offset = num(kf.offset);
      const x = num(kf.x ?? 0) * flip, y = num(kf.y ?? 0);
      const rotate = num(kf.rotate ?? 0) * flip;
      const scale = num(kf.scale ?? 1);
      const sx = num(kf.sx ?? 1) * scale, sy = num(kf.sy ?? 1) * scale;
      out.transform = `translate(${unit("x", x)}, ${unit("y", y)}) rotate(${round(rotate)}deg) scale(${round(sx)}, ${round(sy)})`;
      if (kf.opacity !== undefined) out.opacity = round(num(kf.opacity));
      return out;
    });
  }

  // A motion's opacity, apart from its movement: movement adds to the bounce, but opacity added
  // to a visible picture stays 1, so the overlay scales these by the picture's own opacity.
  // Offsets are filled in first, because dropping frames without opacity would move the rest.
  function fadeFrames(frames, num) {
    if (!frames.some((kf) => kf.opacity !== undefined)) return null;
    const offsets = frames.map((kf) => (kf.offset === undefined ? null : num(kf.offset)));
    if (offsets[0] === null) offsets[0] = 0;
    if (offsets.length > 1 && offsets[offsets.length - 1] === null) offsets[offsets.length - 1] = 1;
    for (let i = 1, last = 0; i < offsets.length; i++) {
      if (offsets[i] === null) continue;
      for (let j = last + 1; j < i; j++) offsets[j] = offsets[last] + ((offsets[i] - offsets[last]) * (j - last)) / (i - last);
      last = i;
    }
    const out = frames.flatMap((kf, i) => (kf.opacity === undefined ? [] : [{ offset: round(offsets[i]), opacity: round(num(kf.opacity)) }]));
    if (out[0].offset > 0) out.unshift({ offset: 0, opacity: 1 });
    if (out[out.length - 1].offset < 1) out.push({ offset: 1, opacity: 1 });
    return out;
  }

  function round(n) {
    return Math.round(n * 10000) / 10000;
  }

  const ORIGINS = { bottom: "50% 100%", center: "50% 50%", top: "50% 0%" };

  function motion(layer, at, num, flip) {
    return {
      kind: "motion",
      at,
      // One rig part's picture instead of the whole avatar, by part id or name.
      part: typeof layer.part === "string" ? layer.part : null,
      origin: ORIGINS[layer.origin] || ORIGINS.bottom,
      keyframes: cssKeyframes(layer.keyframes, num, (_, v) => `${round(v * 100)}%`, flip).map(({ opacity, ...kf }) => kf),
      fade: fadeFrames(layer.keyframes, num),
      options: { duration: num(layer.duration_ms, "duration_ms"), easing: layer.easing || "linear", iterations: num(layer.repeat ?? 1), composite: "add" },
    };
  }

  function sprites(layer, at, num, ctx, impact, flip) {
    const out = [];
    const count = Math.round(num(layer.count ?? 1));
    const every = num(layer.every_ms ?? 0, "every_ms");
    const aspect = aspectOf(layer.image, ctx);
    for (let i = 0; i < count; i++) {
      num.fresh();
      const size = sized(layer.size, ctx.box, aspect, num);
      const pivot = layer.at.pivot || [0.5, 0.5];
      const p = point(layer.at, ctx.box, num, impact, size);
      const self = layer.units === "self";
      const turn = layer.flip === "random" ? (ctx.rand() < 0.5 ? -1 : 1) : layer.flip === "flight" ? flip : 1;
      const unit = (axis, v) => (self ? `${round(v * 100)}%` : `${round(v * (axis === "x" ? ctx.box.w : ctx.box.h))}px`);
      const duration = num(layer.duration_ms, "duration_ms");
      const keyframes = layer.keyframes
        ? cssKeyframes(layer.keyframes, num, unit, 1)
        : fades(layer, duration, num);
      out.push({
        kind: "sprite",
        at: at + i * every,
        image: layer.image,
        w: round(size.w), h: round(size.h),
        left: round(p.x - pivot[0] * size.w), top: round(p.y - pivot[1] * size.h),
        origin: `${pivot[0] * 100}% ${pivot[1] * 100}%`,
        mirror: turn < 0,
        front: layer.z !== "behind",
        keyframes,
        options: { duration, easing: layer.easing || "linear", fill: "both" },
      });
    }
    return out;
  }

  function fades(layer, duration, num) {
    const fadeIn = num(layer.fade_in_ms ?? 0, "fade_in_ms"), fadeOut = num(layer.fade_out_ms ?? 0, "fade_out_ms");
    const frames = [{ opacity: fadeIn ? 0 : 1, offset: 0 }];
    if (fadeIn) frames.push({ opacity: 1, offset: Math.min(1, fadeIn / duration) });
    if (fadeOut) frames.push({ opacity: 1, offset: Math.max(0, 1 - fadeOut / duration) });
    frames.push({ opacity: fadeOut ? 0 : 1, offset: 1 });
    return frames;
  }

  // Projectiles: a path to the aim point (or just past the drawn box on a miss), what the
  // projectile does at the end, and the nested layers timed from the impact.
  function throws(layer, at, num, ctx, index) {
    const out = [];
    const box = ctx.box;
    const count = Math.round(num(layer.count ?? 1));
    const every = num(layer.every_ms ?? 0, "every_ms");
    const chance = num(layer.hit_chance ?? 100);
    const rolled = ctx.hits && ctx.hits[String(index)];
    const aspect = aspectOf(layer.image, ctx);
    for (let i = 0; i < count; i++) {
      num.fresh();
      const hit = rolled && rolled[i] !== undefined ? Boolean(rolled[i]) : ctx.rand() * 100 < chance;
      const size = sized(layer.size, box, aspect, num);
      const aim = point(layer.aim || { anchor: "face" }, box, num, null, null);
      const spread = num((layer.aim && layer.aim.spread) ?? 0);
      aim.x += (ctx.rand() * 2 - 1) * spread * box.drawn.w * box.w;
      aim.y += (ctx.rand() * 2 - 1) * spread * box.drawn.h * box.h;
      const start = origin(layer.from || {}, aim, size, num, ctx);
      const dir = start.x <= aim.x ? 1 : -1;
      let end = aim;
      if (!hit) {
        // A near miss: just outside the drawn box, on the side away from the thrower.
        const beyond = (0.1 + 0.25 * ctx.rand()) * box.drawn.w * box.w;
        const edge = dir > 0 ? (box.drawn.x + box.drawn.w) * box.w : box.drawn.x * box.w;
        end = { x: edge + dir * (beyond + size.w / 2), y: aim.y };
      }
      const flight = num(layer.flight_ms, "flight_ms");
      const when = at + i * every;
      const outcome = hit ? (layer.projectile_on_hit || { kind: "squash" }) : (layer.projectile_on_miss || { kind: "fly_past" });
      out.push(projectile(layer, when, start, end, size, flight, dir, outcome, num, ctx));
      // The avatar's own parts that are knocked back by a hit (`hit` on a part) react too.
      if (hit) out.push({ kind: "hit", at: when + flight, dir });
      const branch = hit ? layer.on_hit : layer.on_miss;
      for (const child of branch || []) {
        out.push(...actions(child, when + flight, num, ctx, end, dir, index));
      }
    }
    return out;
  }

  function origin(from, aim, size, num, ctx) {
    const box = ctx.box;
    if (from.kind === "beside") {
      const side = from.side === "left" ? -1 : from.side === "right" ? 1 : ctx.rand() < 0.5 ? -1 : 1;
      return { x: aim.x + side * (num(from.distance ?? 0.8) * box.w + size.w), y: aim.y + num(from.height ?? -0.4) * box.h };
    }
    if (from.kind === "point") {
      return { x: num(from.x) * ctx.stage.w - box.left, y: num(from.y) * ctx.stage.h - box.top };
    }
    const edges = from.edges && from.edges.length ? from.edges : ["left", "right"];
    const edge = edges[Math.floor(ctx.rand() * edges.length) % edges.length];
    const along = ctx.rand();
    const sx = edge === "left" ? -size.w : edge === "right" ? ctx.stage.w + size.w : along * ctx.stage.w;
    const sy = edge === "top" ? -size.h : edge === "bottom" ? ctx.stage.h + size.h : along * ctx.stage.h * 0.6;
    return { x: sx - box.left, y: sy - box.top };
  }

  // The flight as keyframes along a curve that rises `arc` avatar heights in the middle.
  function projectile(layer, at, start, end, size, flight, dir, outcome, num, ctx) {
    const arc = num(layer.arc ?? 0) * ctx.box.h;
    const spin = num(layer.spin_deg ?? 0) * dir;
    const STEPS = 8;
    const after = outcome.kind === "squash" || outcome.kind === "vanish" ? num(outcome.ms ?? 80) : outcome.kind === "stick" ? num(outcome.ms ?? 600) : flight;
    const total = flight + after;
    const share = flight / total;
    const frames = [];
    for (let s = 0; s <= STEPS; s++) {
      const t = s / STEPS;
      const x = start.x + (end.x - start.x) * t;
      const y = start.y + (end.y - start.y) * t - 4 * arc * t * (1 - t);
      frames.push({ offset: round(t * share), transform: `translate(${round(x - end.x)}px, ${round(y - end.y)}px) rotate(${round(spin * t)}deg)`, opacity: 1 });
    }
    const spun = `rotate(${round(spin)}deg)`;
    if (outcome.kind === "squash") frames.push({ offset: 1, transform: `translate(0px, 0px) ${spun} scale(1.4, 0.4)`, opacity: 0 });
    else if (outcome.kind === "vanish") frames.push({ offset: 1, transform: `translate(0px, 0px) ${spun} scale(0.2)`, opacity: 0 });
    else if (outcome.kind === "stick") frames.push({ offset: round(share + (1 - share) * 0.8), transform: `translate(0px, 0px) ${spun}`, opacity: 1 }, { offset: 1, transform: `translate(0px, 0px) ${spun}`, opacity: 0 });
    else if (outcome.kind === "bounce_off" || outcome.kind === "fall") {
      frames.push(...falling(outcome.kind === "bounce_off", share, end, size, dir, spin, ctx));
    } else if (outcome.kind === "land_beside") {
      frames.push({ offset: round(share + (1 - share) * 0.7), transform: `translate(0px, ${round(size.h / 2)}px) ${spun}`, opacity: 1 }, { offset: 1, transform: `translate(0px, ${round(size.h / 2)}px) ${spun}`, opacity: 0 });
    } else {
      // fly_past: on along the same line for as long again.
      frames.push({ offset: 1, transform: `translate(${round(end.x - start.x)}px, ${round(end.y - start.y)}px) rotate(${round(spin * 2)}deg)`, opacity: 1 });
    }
    return {
      kind: "sprite",
      at,
      image: layer.image,
      w: round(size.w), h: round(size.h),
      left: round(end.x - size.w / 2), top: round(end.y - size.h / 2),
      origin: "50% 50%",
      mirror: dir < 0,
      front: true,
      keyframes: frames,
      options: { duration: total, easing: layer.easing || "linear", fill: "both" },
    };
  }

  // After the impact (or a miss) under gravity: a bounce off springs up and back first, a fall
  // only drops. Either lands on the bottom edge of the stage, bounces on it and fades. All in
  // keyframes, so it costs the overlay nothing; the time after the impact stays as long as the
  // flight.
  function falling(kicked, share, end, size, dir, spin, ctx) {
    const floor = Math.max(size.h, ctx.stage.h - ctx.box.top - end.y - size.h / 2);
    // A bounce off rises `up` pixels (a third of the avatar's height) and lands at `land` of the
    // time after the impact. With y = v·t + g·t²/2 and v = −√(2·g·up), √g follows from a square
    // equation: √g = (√(2·up) + √(2·up + 2·floor)) / land.
    const land = kicked ? 0.55 : 0.45;
    const up = kicked ? ctx.box.h / 3 : 0;
    const gravity = ((Math.sqrt(2 * up) + Math.sqrt(2 * up + 2 * floor)) / land) ** 2;
    const rise = -Math.sqrt(2 * gravity * up);
    // It springs back towards the thrower; a miss drifts on the way it flew.
    const away = (kicked ? -dir : dir) * size.w * (kicked ? 1.5 : 0.4);
    const bounce = kicked ? 0.4 : 0.3;
    const STEPS = 16;
    const frames = [];
    let y = 0, v = rise, prev = 0;
    for (let s = 1; s <= STEPS; s++) {
      const u = s / STEPS;
      const dt = u - prev;
      prev = u;
      v += gravity * dt;
      y += v * dt - (gravity * dt * dt) / 2;
      if (y > floor) {
        y = floor;
        v = -Math.abs(v) * bounce;
      }
      frames.push({
        offset: round(share + (1 - share) * u),
        transform: `translate(${round(away * u)}px, ${round(y)}px) rotate(${round(spin * (1 + u))}deg)`,
        opacity: u <= 0.75 ? 1 : round((1 - u) / 0.25),
      });
    }
    return frames;
  }

  function text(layer, at, num, ctx, impact) {
    return {
      kind: "text",
      at,
      text: fill(layer.text, ctx.words),
      style: layer.style || "caption",
      point: point(layer.at || { anchor: "head" }, ctx.box, num, impact, null),
      duration: num(layer.duration_ms, "duration_ms"),
    };
  }

  // Longest a costume "until stopped" stays on (SPEC §3.3), as a safety net.
  const UNTIL_STOPPED_MS = 4 * 3600 * 1000;

  // A costume: what to wear, for how long, and how it comes and goes. The overlay looks up
  // the avatar's own costume by name; only the transition counts in the effect's length.
  function costume(layer, at, num) {
    const t = layer.transition || {};
    const kind = ["fade", "puff"].includes(t.kind) ? t.kind : "cut";
    return {
      kind: "costume",
      at,
      duration: layer.duration_ms === "until_stopped" ? UNTIL_STOPPED_MS : Math.max(0, num(layer.duration_ms, "duration_ms")),
      source: layer.source || { from: "effect" },
      frames: layer.frames || null,
      fallback: layer.fallback === "effect_frames" ? "effect_frames" : "skip",
      fit: layer.fit === "canvas" ? "canvas" : "avatar_box",
      transition: { kind, ms: kind === "cut" ? 0 : Math.min(2000, Math.max(0, num(t.ms ?? 0))) },
    };
  }

  // Actions of one layer. `impact` and `dir` are set inside on_hit/on_miss.
  function actions(layer, offset, num, ctx, impact = null, dir = 1, index = 0) {
    if (layer.enabled === false) return [];
    const at = offset + num(layer.at_ms ?? 0, "at_ms");
    const flip = layer.mirror === "flight" ? dir : 1;
    switch (layer.kind) {
      case "motion": return [motion(layer, at, num, flip)];
      case "sprite": return sprites(layer, at, num, ctx, impact, dir);
      case "throw": return throws(layer, at, num, ctx, index);
      case "text": return [text(layer, at, num, ctx, impact)];
      case "sound": return [{ kind: "sound", at, file: layer.file, volume: Math.min(1, Math.max(0, num(layer.volume ?? 1))) }];
      case "costume": return [costume(layer, at, num)];
      default: return [];
    }
  }

  // The whole plan of one effect play, sorted by start time, with its length.
  //   ctx: { box: { w, h, left, top, drawn: { x, y, w, h } }, stage: { w, h }, seed, hits,
  //          params, words: { lang, viewer, target, input }, aspect(image) }
  function plan(effect, ctx) {
    const rand = prng(ctx.seed ?? 1);
    const full = { ...ctx, rand, box: { ...ctx.box, drawn: ctx.box.drawn || { x: 0, y: 0, w: 1, h: 1 }, rand } };
    full.stage = ctx.stage || { w: full.box.w, h: full.box.h };
    full.words = ctx.words || { lang: "en" };
    const num = resolver(effect, ctx.params, rand);
    const list = [];
    (effect.layers || []).forEach((layer, index) => list.push(...actions(layer, 0, num, full, null, 1, index)));
    list.sort((a, b) => a.at - b.at);
    let length = 0;
    for (const a of list) {
      const own = a.kind === "motion" ? a.options.duration * a.options.iterations
        : a.kind === "sprite" ? a.options.duration
          : a.kind === "text" ? a.duration
            : a.kind === "costume" ? a.transition.ms : 0;
      length = Math.max(length, a.at + own);
    }
    return { length, actions: list };
  }

  return { prng, resolver, plan, fill, SHAPE_ASPECT };
})();

if (typeof module !== "undefined") module.exports = ftFxCore;
