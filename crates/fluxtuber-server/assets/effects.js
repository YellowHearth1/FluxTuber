// Redeem effects for the OBS overlay. Each effect is an effect file (docs/effects/SPEC.md);
// effects-core.js plans what to draw and when, and this file draws it with SVG shapes, pictures
// and the Web Animations API, so no emoji fonts are needed inside OBS.
//
// ftEffects.play(root, effectId, viewer, showNames, extra) returns a promise that settles when
// the effect ends or is dropped. `extra` may carry the server's seed, hits and params.
// ftEffects.stopAll() ends everything at once.
"use strict";

const ftEffects = (() => {
  const core = typeof ftFxCore !== "undefined" ? ftFxCore : require("./effects-core.js");
  const SVG_NS = "http://www.w3.org/2000/svg";
  // Overlay budget (SPEC §5): live sprites and texts, and sounds at once.
  const MAX_NODES = 48;
  const MAX_SOUNDS = 4;

  const settings = { sound: true, volume: 1, lang: "en", timeScale: 1 };
  const manifests = new Map(); // effect id -> promise of its effect file, or null
  const slots = new WeakMap(); // avatar root -> { running: [], waiting: [] }
  const running = new Set();
  let generation = 0; // bumped by stopAll so waiting effects never start
  let liveNodes = 0;
  const sounds = [];
  const costumes = new Map(); // avatar root -> timer that takes its costume off

  function svg(tag, attrs, children = []) {
    const el = document.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    for (const child of children) el.append(child);
    return el;
  }

  function heart(size) {
    return svg("svg", { viewBox: "0 0 32 30", width: size, height: size }, [
      svg("path", {
        d: "M16 29 C7 22 1 16 1 9.5 C1 4.5 5 1 9.5 1 C12.5 1 14.7 2.6 16 5 C17.3 2.6 19.5 1 22.5 1 C27 1 31 4.5 31 9.5 C31 16 25 22 16 29Z",
        fill: "#ff4f7b", stroke: "#b3123f", "stroke-width": "1.5",
      }),
    ]);
  }

  function tomato(size) {
    return svg("svg", { viewBox: "0 0 40 40", width: size, height: size }, [
      svg("circle", { cx: "20", cy: "22", r: "16", fill: "#e5322d", stroke: "#9e1c18", "stroke-width": "1.5" }),
      svg("path", { d: "M20 6 L23 11 L29 9 L25 14 L20 12 L15 14 L11 9 L17 11Z", fill: "#3f9b2f" }),
      svg("ellipse", { cx: "13", cy: "17", rx: "4", ry: "2.5", fill: "#ff8a80", opacity: "0.8" }),
    ]);
  }

  function splat(size) {
    const blobs = [];
    for (let i = 0; i < 9; i++) {
      const a = (i / 9) * Math.PI * 2;
      const d = 14 + (i % 3) * 4;
      blobs.push(svg("circle", { cx: 30 + Math.cos(a) * d, cy: 30 + Math.sin(a) * d, r: 3 + (i % 2) * 2, fill: "#d92b25" }));
    }
    return svg("svg", { viewBox: "0 0 60 60", width: size, height: size }, [
      svg("circle", { cx: "30", cy: "30", r: "15", fill: "#e5322d" }),
      ...blobs,
      svg("circle", { cx: "26", cy: "26", r: "3", fill: "#f8d22f" }),
      svg("circle", { cx: "34", cy: "32", r: "2.5", fill: "#f8d22f" }),
    ]);
  }

  function hammer(size) {
    return svg("svg", { viewBox: "0 0 60 60", width: size, height: size }, [
      svg("rect", { x: "27", y: "22", width: "6", height: "36", rx: "3", fill: "#c98b4a", stroke: "#7a4f22", "stroke-width": "1.5" }),
      svg("rect", { x: "8", y: "6", width: "44", height: "20", rx: "6", fill: "#ff5ca8", stroke: "#a3266a", "stroke-width": "2" }),
      svg("rect", { x: "10", y: "9", width: "40", height: "5", rx: "2.5", fill: "#ffd1e8" }),
    ]);
  }

  function hand(size) {
    return svg("svg", { viewBox: "0 0 60 40", width: size, height: size * 0.66 }, [
      svg("path", {
        d: "M4 22 C4 14 10 10 18 10 L44 10 C48 10 50 13 50 15 C54 15 56 18 56 21 C56 25 53 27 50 27 L46 27 C46 31 43 34 38 34 L18 34 C10 34 4 30 4 22Z",
        fill: "#ffd7b0", stroke: "#a86b3c", "stroke-width": "2",
      }),
      svg("path", { d: "M22 10 L22 18 M31 10 L31 18 M40 10 L40 18", stroke: "#a86b3c", "stroke-width": "1.5", fill: "none" }),
    ]);
  }

  function star(size) {
    return svg("svg", { viewBox: "0 0 40 40", width: size, height: size }, [
      svg("path", { d: "M20 2 L25 15 L39 15 L28 24 L32 38 L20 30 L8 38 L12 24 L1 15 L15 15Z", fill: "#ffd43b", stroke: "#b8860b", "stroke-width": "1.5" }),
    ]);
  }

  function sparkle(size) {
    return svg("svg", { viewBox: "0 0 40 40", width: size, height: size }, [
      svg("path", { d: "M20 0 C22 14 26 18 40 20 C26 22 22 26 20 40 C18 26 14 22 0 20 C14 18 18 14 20 0Z", fill: "#fff7c2", stroke: "#e0b400", "stroke-width": "1" }),
    ]);
  }

  function puff(size) {
    return svg("svg", { viewBox: "0 0 60 60", width: size, height: size }, [
      svg("circle", { cx: "22", cy: "34", r: "14", fill: "#eeeeee" }),
      svg("circle", { cx: "38", cy: "32", r: "16", fill: "#f5f5f5" }),
      svg("circle", { cx: "30", cy: "20", r: "14", fill: "#ffffff" }),
    ]);
  }

  const SHAPES = { heart, tomato, splat, hammer, hand, star, sparkle, puff };

  function picture(effectId, image, w, h) {
    if (image.startsWith("builtin:")) {
      const node = (SHAPES[image.slice(8)] || star)(w);
      node.setAttribute("width", w);
      node.setAttribute("height", h);
      return node;
    }
    const img = document.createElement("img");
    img.src = `/api/effects/${encodeURIComponent(effectId)}/media?path=${encodeURIComponent(image)}`;
    img.alt = "";
    img.style.width = "100%";
    img.style.height = "100%";
    return img;
  }

  // Effect files are fetched once per overlay and kept.
  function manifest(id) {
    if (!manifests.has(id)) {
      manifests.set(id, fetch(`/api/effects/${encodeURIComponent(id)}`)
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null));
    }
    return manifests.get(id);
  }

  // A layer over (or behind) the avatar for pieces of one effect; same size as the avatar.
  function layer(root, behind) {
    const div = document.createElement("div");
    div.className = behind ? "fx fx-behind" : "fx";
    div.style.cssText = `position:absolute;left:0;top:0;width:100%;height:100%;pointer-events:none;overflow:visible${behind ? ";z-index:-1" : ""}`;
    root.append(div);
    return div;
  }

  function track(entry, animation) {
    entry.animations.push(animation);
    return animation;
  }

  function spawn(entry, node) {
    liveNodes++;
    entry.spawned.push(node);
    return node;
  }

  function sprite(entry, a) {
    if (liveNodes >= MAX_NODES) {
      if (!entry.warned) { entry.warned = true; console.warn("FluxTuber: too many effect pieces on screen, some were skipped"); }
      return;
    }
    const holder = document.createElement("div");
    holder.style.cssText = `position:absolute;left:${a.left}px;top:${a.top}px;width:${a.w}px;height:${a.h}px;transform-origin:${a.origin}`;
    const inner = picture(entry.effect.id, a.image, a.w, a.h);
    if (a.mirror) inner.style.transform = "scaleX(-1)";
    holder.append(inner);
    (a.front ? entry.front() : entry.behind()).append(spawn(entry, holder));
    track(entry, holder.animate(a.keyframes, a.options));
  }

  function text(entry, a) {
    if (liveNodes >= MAX_NODES || !a.text) return;
    const tag = document.createElement("div");
    tag.className = `fx-text fx-text-${a.style}`;
    tag.textContent = a.text;
    tag.style.left = `${a.point.x}px`;
    tag.style.top = `${a.point.y}px`;
    entry.front().append(spawn(entry, tag));
    track(entry, tag.animate([{ opacity: 0 }, { opacity: 1, offset: 0.1 }, { opacity: 1, offset: 0.85 }, { opacity: 0 }], { duration: a.duration, fill: "forwards" }));
  }

  function sound(entry, a) {
    if (!settings.sound || typeof Audio === "undefined") return;
    while (sounds.length >= MAX_SOUNDS) sounds.shift().pause();
    const builtin = a.file.startsWith("builtin:") ? a.file.slice(8) : null;
    const audio = new Audio(builtin ? `/assets/sounds/${encodeURIComponent(builtin)}.wav`
      : `/api/effects/${encodeURIComponent(entry.effect.id)}/media?path=${encodeURIComponent(a.file)}`);
    audio.volume = Math.min(1, a.volume * settings.volume);
    sounds.push(audio);
    audio.addEventListener("ended", () => sounds.splice(sounds.indexOf(audio) >>> 0, 1));
    audio.play().catch(() => {});
  }

  function start(entry, a) {
    if (entry.over) return;
    if (a.kind === "motion" && a.part) {
      // Only that part's own picture moves, about its pivot; a frames avatar or an avatar
      // without such a part does not move at all.
      const avatar = entry.root.ftAvatar;
      for (const img of avatar && avatar.part ? avatar.part(a.part) : []) move(entry, img, a);
    } else if (a.kind === "motion") {
      entry.root.style.transformOrigin = a.origin;
      move(entry, entry.root, a);
    } else if (a.kind === "sprite") sprite(entry, a);
    else if (a.kind === "text") text(entry, a);
    else if (a.kind === "sound") sound(entry, a);
    else if (a.kind === "costume") costume(entry.root, entry.effect.id, chosen(a, entry.job.extra.costume));
    else if (a.kind === "hit") knock(entry.root, a.dir);
  }

  // A thrown thing hit the avatar: parts with `hit`, and the parts hanging from them, are
  // pushed away from the thrower (`dir` 1 flies to the right) and come back; the part itself
  // turns too. The avatar's own reaction, so it is not cut short when the effect ends. The
  // push goes along the part's own drawing, which is the avatar's unless the part is turned.
  function knock(root, dir) {
    const avatar = root.ftAvatar;
    for (const { img, hit, own } of avatar && avatar.hits ? avatar.hits() : []) {
      const push = dir * (hit.push_px ?? 12);
      const turn = own ? dir * (hit.turn_deg || 0) : 0;
      img.animate([
        { transform: "translate(0px, 0px) rotate(0deg)" },
        { transform: `translate(${push}px, 0px) rotate(${turn}deg)`, offset: 0.25, easing: "ease-in-out" },
        { transform: "translate(0px, 0px) rotate(0deg)" },
      ], { duration: hit.duration_ms || 400, composite: "add" });
    }
  }

  // A motion on one element: the movement adds to what already moves it, and a fade is scaled
  // by the element's opacity now, so a hidden picture stays hidden and a faint one stays faint.
  function move(entry, el, a) {
    track(entry, el.animate(a.keyframes, a.options));
    if (!a.fade) return;
    const base = Number(getComputedStyle(el).opacity) || 0;
    const frames = a.fade.map((f) => ({ offset: f.offset, opacity: Math.round(f.opacity * base * 10000) / 10000 }));
    track(entry, el.animate(frames, { ...a.options, composite: "replace" }));
  }

  // The streamer's per-person choice (SPEC §6.4): one of the person's own avatar costumes in
  // place of what the effect puts on, or no costume at all (`null`, so nothing is worn).
  function chosen(a, choice) {
    if (!a || !choice) return a;
    if (choice.skip) return null;
    if (typeof choice.costume !== "string") return a;
    return { ...a, source: { from: "avatar", costume: choice.costume }, fallback: "skip" };
  }

  // Costumes (SPEC §3.3): one per avatar, outliving the effect that put it on. A new costume
  // replaces the running one; the same transition plays when it comes and when it goes.
  function costume(root, effectId, a) {
    const avatar = root.ftAvatar;
    if (!avatar || !a) return;
    const old = costumes.get(root);
    if (old) clearTimeout(old);
    let worn = false;
    transition(root, a.transition, () => { worn = avatar.wear(a, effectId); });
    if (!worn && a.transition.kind === "cut") return costumes.delete(root);
    costumes.set(root, setTimeout(() => {
      costumes.delete(root);
      transition(root, a.transition, () => avatar.takeOff());
    }, (a.transition.ms + a.duration) * settings.timeScale));
  }

  // A cut swaps at once; a fade swaps and brings the avatar back from faint; a puff hides the
  // swap behind a smoke cloud halfway through.
  function transition(root, t, swap) {
    const ms = t.ms * settings.timeScale;
    if (t.kind === "cut" || ms <= 0) return swap();
    if (t.kind === "fade") {
      swap();
      root.animate([{ opacity: 0.15 }, { opacity: 1 }], { duration: ms });
      return;
    }
    const cloud = document.createElement("div");
    cloud.style.cssText = "position:absolute;left:-10%;top:-10%;width:120%;height:120%;pointer-events:none;z-index:2";
    const shape = puff(root.offsetWidth || 100);
    shape.setAttribute("width", "100%");
    shape.setAttribute("height", "100%");
    cloud.append(shape);
    root.append(cloud);
    cloud.animate([{ opacity: 0, transform: "scale(0.6)" }, { opacity: 1, transform: "scale(1)", offset: 0.4 }, { opacity: 1, offset: 0.6 }, { opacity: 0, transform: "scale(1.1)" }], { duration: ms });
    setTimeout(swap, ms / 2);
    setTimeout(() => cloud.remove(), ms);
  }

  // Name of the viewer above the avatar while the effect plays. textContent only.
  function caption(entry, viewer, duration) {
    const tag = document.createElement("div");
    tag.className = "fx-viewer";
    tag.textContent = viewer;
    entry.root.append(tag);
    entry.nodes.push(tag);
    track(entry, tag.animate([{ opacity: 0 }, { opacity: 1, offset: 0.1 }, { opacity: 1, offset: 0.85 }, { opacity: 0 }], { duration, fill: "forwards" }));
  }

  function measure(root) {
    const rect = root.getBoundingClientRect ? root.getBoundingClientRect() : { left: 0, top: 0 };
    const page = typeof document.documentElement === "object" && document.documentElement;
    // The avatar's own points from its file, when it has them (SPEC §8).
    const own = (root.ftAvatar && root.ftAvatar.points()) || {};
    return {
      box: { w: root.offsetWidth || 1, h: root.offsetHeight || 1, left: rect.left || 0, top: rect.top || 0, drawn: own.drawn, anchors: own.anchors },
      stage: { w: (page && page.clientWidth) || 1920, h: (page && page.clientHeight) || 1080 },
    };
  }

  function begin(job) {
    const { root, effect, viewer, showNames, extra } = job;
    const entry = {
      root, effect, job, timers: [], animations: [], nodes: [], spawned: [], over: false, warned: false,
      front: () => entry.frontLayer || (entry.frontLayer = entry.nodes[entry.nodes.push(layer(root, false)) - 1]),
      behind: () => entry.behindLayer || (entry.behindLayer = entry.nodes[entry.nodes.push(layer(root, true)) - 1]),
    };
    const where = measure(root);
    const plan = core.plan(effect, {
      ...where,
      seed: extra.seed ?? Math.floor(Math.random() * 4294967296),
      hits: extra.hits,
      params: extra.params,
      words: { lang: settings.lang, viewer, target: extra.target || "", input: extra.input || "" },
    });
    running.add(entry);
    slot(root).running.push(entry);
    for (const a of plan.actions) {
      const at = a.at * settings.timeScale;
      if (at <= 0) start(entry, a);
      else entry.timers.push(setTimeout(() => start(entry, a), at));
    }
    if (viewer && showNames && effect.caption !== false) caption(entry, viewer, Math.max(plan.length, 300));
    entry.timers.push(setTimeout(() => finish(entry), (plan.length + 50) * settings.timeScale));
  }

  function finish(entry) {
    if (entry.over) return;
    entry.over = true;
    running.delete(entry);
    for (const t of entry.timers) clearTimeout(t);
    for (const a of entry.animations) a.cancel();
    for (const n of entry.spawned) { n.remove(); liveNodes--; }
    for (const n of entry.nodes) n.remove();
    const s = slot(entry.root);
    s.running = s.running.filter((e) => e !== entry);
    entry.job.resolve();
    pump(entry.root);
  }

  function slot(root) {
    let s = slots.get(root);
    if (!s) { s = { running: [], waiting: [] }; slots.set(root, s); }
    return s;
  }

  function stacking(effect) {
    const s = effect.stacking || {};
    return { mode: s.mode || "queue", maxWaiting: s.max_waiting ?? 5, maxTogether: s.max_together ?? 3 };
  }

  // Starts what may start on this avatar now (SPEC §5).
  function pump(root) {
    const s = slot(root);
    while (s.waiting.length) {
      const job = s.waiting[0];
      if (job.ticket !== generation || !root.isConnected) { s.waiting.shift().resolve(); continue; }
      const rule = stacking(job.effect);
      const free = rule.mode === "together" ? s.running.length < rule.maxTogether : s.running.length === 0;
      if (!free) return;
      s.waiting.shift();
      begin(job);
    }
  }

  function enqueue(job) {
    const s = slot(job.root);
    const rule = stacking(job.effect);
    const same = s.running.filter((e) => e.effect.id === job.effect.id);
    if (rule.mode === "skip_if_running" && same.length) return job.resolve();
    if (rule.mode === "restart") for (const e of same) finish(e);
    if ((s.running.length || s.waiting.length) && s.waiting.length >= rule.maxWaiting) return job.resolve();
    s.waiting.push(job);
    pump(job.root);
  }

  function play(root, effectId, viewer = "", showNames = true, extra = {}) {
    const ticket = generation;
    return manifest(effectId).then((effect) => new Promise((resolve) => {
      if (!effect || ticket !== generation || !root.isConnected) return resolve();
      enqueue({ root, effect, viewer, showNames, extra, ticket, resolve });
    }));
  }

  // Puts back a costume that an earlier play put on, after the overlay reloaded (SPEC §6.3):
  // the same play is planned again and only its costume is worn, at once, for what is left.
  function resume(root, effectId, extra, remainingMs) {
    return manifest(effectId).then((effect) => {
      if (!effect || !root.isConnected || !(remainingMs > 0)) return;
      const plan = core.plan(effect, {
        ...measure(root),
        seed: extra.seed ?? 1,
        hits: extra.hits,
        params: extra.params,
        words: { lang: settings.lang, viewer: "", target: extra.target || "", input: extra.input || "" },
      });
      const worn = chosen(plan.actions.filter((a) => a.kind === "costume").pop(), extra.costume);
      if (!worn) return;
      costume(root, effectId, { ...worn, duration: Math.min(worn.duration, remainingMs / settings.timeScale), transition: { kind: "cut", ms: 0 } });
    });
  }

  function stopAll() {
    generation++;
    for (const [root, timer] of costumes) {
      clearTimeout(timer);
      if (root.ftAvatar) root.ftAvatar.takeOff();
    }
    costumes.clear();
    for (const entry of [...running]) finish(entry);
    for (const a of sounds.splice(0)) a.pause();
  }

  // Takes the costume off one avatar now, the way it was put on.
  function takeOff(root) {
    const timer = costumes.get(root);
    if (timer === undefined) return;
    clearTimeout(timer);
    costumes.delete(root);
    if (root.ftAvatar) root.ftAvatar.takeOff();
  }

  function configure(options) {
    Object.assign(settings, options);
  }

  return { play, resume, stopAll, takeOff, configure };
})();

if (typeof module !== "undefined") module.exports = ftEffects;
