// Checks expressions and toggles in the overlay (assets/expressions.js) without a browser:
// the same cases as `moods_and_toggles_decide_what_shows` in
// crates/fluxtuber-format/src/expression_tests.rs, then pictures swapped on a rig, a costume
// that keeps its own picture until it comes off, and a frames avatar showing its mood.
//
// Usage: node tools/overlay/expressions_check.js crates/fluxtuber-server/assets
const vm = require("vm");
const fs = require("fs");
const path = require("path");

const dir = process.argv[2];
let failed = false;
const say = (label, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  console.log(`${ok ? "ok  " : "FAIL"} ${label}: ${JSON.stringify(got)}`);
  if (!ok) failed = true;
};

function el(tag) {
  return { tag, style: {}, dataset: {}, children: [], className: "", src: "",
    append(...c) { this.children.push(...c); }, remove() { this.removed = true; },
    addEventListener() {}, replaceChildren(...c) { this.children = c; },
    get childElementCount() { return this.children.length; },
    classList: { list: [], add(x) { this.list.push(x); } } };
}
const ctx = {
  location: { search: "", protocol: "http:", host: "x" }, URLSearchParams,
  document: { getElementById: () => el("div"), createElement: el, body: el("body") },
  Image: function () { return el("img"); }, performance: { now: () => 0 }, requestAnimationFrame: () => {},
  setTimeout: () => 0, clearTimeout() {}, console, fetch: async () => ({ ok: true, json: async () => ({}) }),
  WebSocket: function () {}, ftEffects: { play: async () => {}, resume: async () => {}, stopAll() {}, configure() {} },
  ftKeyedImageUrl: async (u) => u, navigator: { language: "en" },
  Math, Number, Set, Map, Object, JSON, Promise, Infinity, Boolean, Array,
};
ctx.window = ctx;
vm.createContext(ctx);
for (const file of ["costumes.js", "expressions.js", "bounce.js", "motion.js", "mouths.js", "face.js", "bend.js", "shade.js", "tint.js", "overlay-options.js", "overlay-view.js"]) {
  vm.runInContext(fs.readFileSync(path.join(dir, file), "utf8"), ctx);
}
vm.runInContext(fs.readFileSync(path.join(dir, "overlay.js"), "utf8") +
  "\n;globalThis.__t = { animate, ftExpressions, ftCostumes };", ctx);
const { animate, ftExpressions } = ctx.__t;

const manifest = {
  canvas: { width: 400, height: 500 },
  effects: {},
  avatar: { kind: "rig", parts: ["body", "smile", "tears", "glasses", "cap", "crown"].map((id) => ({ id, image: `images/${id}.png` })) },
  expressions: [
    { name: "sad", parts: { smile: "images/frown.png" }, show: ["tears"] },
    { name: "sleepy", hide: ["smile"] },
    { name: "wave", moves: { body: { dx: 10, dy: -5, turn_deg: 30 } } },
  ],
  toggles: [
    { name: "glasses", parts: ["glasses"], on: true },
    { name: "cap", parts: ["cap"], group: "hats" },
    { name: "crown", parts: ["crown"], group: "hats" },
  ],
};
const hidden = (mood) => [...ftExpressions.shown(manifest, mood).hidden].sort();
say("as drawn", hidden(undefined), ["cap", "crown", "tears"]);
say("sad", hidden({ expression: "sad" }), ["cap", "crown"]);
say("sad swaps the smile", ftExpressions.shown(manifest, { expression: "sad" }).swaps, { smile: "images/frown.png" });
say("sleepy with every toggle off", hidden({ expression: "sleepy", toggles: [] }), ["cap", "crown", "glasses", "smile", "tears"]);
say("unknown mood is as drawn", hidden({ expression: "nope" }), hidden(undefined));

// A rig view as overlay.js builds it, with pictures loaded through showPicture.
function rigView() {
  const loads = [];
  const parts = manifest.avatar.parts.map((part) => {
    const img = el("img");
    img.name = part.id;
    return { part, img, chain: [part], appliedUrl: `/a/${part.image}` };
  });
  const view = {
    manifest, parts, hidden: new Set(), canvas: el("div"), root: el("div"), scale: 1,
    nextBlinkAt: 1e9, blinkUntil: 0, talkStartedAt: -1e9, moving: false,
    pictureUrl: (p) => `/a/${p}`,
    showPicture: (img, url) => { loads.push(`${img.name}=${url}`); img.src = url; },
  };
  return { view, loads };
}
const { view, loads } = rigView();
ftExpressions.apply(view, { expression: "sad" });
say("sad loads only the swapped picture", loads.splice(0), ["smile=/a/images/frown.png"]);
animate(view, "1", 10);
const visible = () => view.parts.filter((p) => p.img.style.display === "").map((p) => p.part.id);
say("sad shows tears and glasses", visible(), ["body", "smile", "tears", "glasses"]);

// A costume wears the smile: the mood leaves it alone until the costume comes off.
view.costume = { saved: new Map([[view.parts[1].img, "/a/images/smile.png"]]) };
ftExpressions.apply(view, { expression: "sleepy" });
say("worn part waits for the costume", loads.splice(0), []);
view.costume = null;
ftExpressions.apply(view, view.mood);
say("after the costume the mood picture comes back", loads.splice(0), ["smile=/a/images/smile.png"]);

// A mood that moves a part: the body goes 10 right, 5 up and turns 30 degrees, and back.
const bodyAt = () => view.parts[0].img.style.transform.split(" scale")[0];
ftExpressions.apply(view, { expression: "wave" });
animate(view, "1", 30);
say("wave moves and turns the body", bodyAt(), "translate(10px, -5px) rotate(30deg)");
ftExpressions.apply(view, {});
animate(view, "1", 40);
say("as drawn puts it back", bodyAt(), "translate(0px, 0px) rotate(0deg)");

// A frames avatar shows its mood's pictures, but its own muted picture still wins.
const frames = {};
for (const k of ["idle", "talk", "muted"]) { frames[k] = el("img"); frames[k].name = k; }
const fview = {
  manifest: { canvas: { width: 10, height: 10 }, effects: {}, expressions: [{ name: "angry", frames: { idle: "images/a.png", talk: "images/at.png" } }] },
  frames, canvas: el("div"), root: el("div"), scale: 1, nextBlinkAt: 1e9, blinkUntil: 0, talkStartedAt: -1e9, moving: false,
  pictureUrl: (p) => p, showPicture: (img, url) => { img.src = url; },
};
ftExpressions.apply(fview, { expression: "angry" });
for (const [k, img] of Object.entries(fview.moodFrames)) img.name = `angry-${k}`;
const on = () => [...Object.values(fview.frames), ...Object.values(fview.moodFrames || {})]
  .filter((i) => i.style.display === "").map((i) => i.name);
animate(fview, "1", 10);
say("frames mood replaces idle", on(), ["angry-idle"]);
vm.runInContext("presence.muted = new Set(['1'])", ctx);
animate(fview, "1", 20);
say("own muted picture wins over the mood", on(), ["muted"]);
ftExpressions.apply(fview, {});
say("back as drawn removes the mood pictures", fview.moodFrames, null);

if (failed) process.exitCode = 1;
