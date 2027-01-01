// Checks which frame or rig part the overlay shows for muted and deafened people. Runs
// overlay.js in node with a stubbed page; no browser needed.
//
// Usage: node tools/overlay/voice_check.js crates/fluxtuber-server/assets
const vm = require("vm");
const fs = require("fs");
function el(tag) {
  return { tag, style: {}, dataset: {}, children: [], className: "", append(...c) { this.children.push(...c); },
    addEventListener() {}, replaceChildren(...c) { this.children = c; }, get childElementCount() { return this.children.length; },
    classList: { list: [], add(x) { this.list.push(x); } } };
}
const ctx = {
  location: { search: "", protocol: "http:", host: "x" }, URLSearchParams,
  document: { getElementById: () => el("div"), createElement: el, body: el("body") },
  Image: function () { return el("img"); }, performance: { now: () => 0 }, requestAnimationFrame: () => {},
  setTimeout: () => 0, clearTimeout() {}, console, fetch: async () => ({ ok: true, json: async () => ({}) }),
  WebSocket: function () {}, ftEffects: { play: async () => {}, resume: async () => {}, stopAll() {}, configure() {} }, ftKeyedImageUrl: async (u) => u,
  navigator: { language: "en" },
  Math, Number, Set, Map, Object, JSON, Promise, Infinity, Boolean,
};
ctx.window = ctx;
vm.createContext(ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "costumes.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "bounce.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "motion.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "mouths.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "face.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "bend.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "shade.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "tint.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "overlay-options.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "overlay-view.js"), "utf8"), ctx);
vm.runInContext(fs.readFileSync(require("path").join(process.argv[2], "overlay.js"), "utf8") +
  "\n;globalThis.__t = { animate, setPresence: (p) => readPresence(p), setSpeaking: (s) => { speaking = new Set(s); }, ftFace };", ctx);
const t = ctx.__t;
function framesView(keys) {
  const frames = {};
  for (const k of keys) { frames[k] = el("img"); frames[k].name = k; }
  return { manifest: { effects: {} }, canvas: el("div"), root: el("div"), scale: 1, nextBlinkAt: 1e9, blinkUntil: 0, talkStartedAt: -1e9, frames, moving: false };
}
const shown = (v) => Object.values(v.frames).filter((i) => i.style.display === "").map((i) => i.name).join(",");
const say = (label, got, want) => { console.log((got === want ? "ok  " : "FAIL") + " " + label + ": " + got); if (got !== want) process.exitCode = 1; };
function frameCase(label, keys, presence, speaking, want) {
  t.setPresence({ active: true, in_voice: ["1"], ...presence }); t.setSpeaking(speaking);
  const v = framesView(keys); t.animate(v, "1", 10); say(label, shown(v), want);
}
const all = ["idle", "talk", "muted", "deafened"];
frameCase("talking", all, {}, ["1"], "talk");
frameCase("muted while a report says talking", all, { muted: ["1"] }, ["1"], "muted");
frameCase("deafened", all, { deafened: ["1"] }, [], "deafened");
frameCase("deafened without own picture uses muted", ["idle", "talk", "muted"], { deafened: ["1"] }, [], "muted");
frameCase("muted without own picture stays idle", ["idle", "talk"], { muted: ["1"] }, ["1"], "idle");
frameCase("muted ignores deafened picture", ["idle", "talk", "deafened"], { muted: ["1"] }, [], "idle");

function rigView() {
  const parts = [["body", {}], ["mic_off", { mic: "closed" }], ["mic_on", { mic: "open" }], ["deaf", { sound: "closed" }]]
    .map(([id, extra]) => { const part = { id, ...extra }; const img = el("img"); img.name = id; return { part, img, chain: [part] }; });
  return { manifest: { effects: {} }, canvas: el("div"), root: el("div"), scale: 1, nextBlinkAt: 1e9, blinkUntil: 0, talkStartedAt: -1e9, parts, moving: false };
}
function rigCase(label, presence, want) {
  t.setPresence({ active: true, in_voice: ["1"], ...presence }); t.setSpeaking([]);
  const v = rigView(); t.animate(v, "1", 10);
  say(label, v.parts.filter((p) => p.img.style.display === "").map((p) => p.img.name).join(","), want);
}
rigCase("rig mic on", {}, "body,mic_on");
rigCase("rig muted", { muted: ["1"] }, "body,mic_off");
rigCase("rig deafened counts as muted", { deafened: ["1"] }, "body,mic_off,deaf");

// A costume with whole pictures hides the avatar's own frames, follows talking, and adds its
// colour filter after the brightness, on the avatar's pictures only.
{
  t.setPresence({ active: true, in_voice: ["1"] }); t.setSpeaking(["1"]);
  const v = framesView(["idle", "talk"]);
  v.manifest.effects = { brighten_on_talk: 1.2 };
  const idle = el("img"), talk = el("img");
  idle.name = "frog idle"; talk.name = "frog talk";
  const holder = el("div");
  holder.parentNode = v.root;
  v.costume = { frames: { idle, talk }, filter: "hue-rotate(90deg)", holder };
  v.parts = [];
  t.animate(v, "1", 10);
  say("costume hides own frames", shown(v), "");
  say("costume talks", [idle, talk].filter((i) => i.style.display === "").map((i) => i.name).join(","), "frog talk");
  say("costume filter", v.canvas.style.filter, "brightness(1.2) hue-rotate(90deg)");
  say("costume pictures beside the canvas", holder.style.filter, "brightness(1.2) hue-rotate(90deg)");
  say("effect pieces and the name keep their colours", v.root.style.filter, undefined);
}

// The kinds of jump (bounce.js): talk starts at 0 ms, one jump lasts 100 ms, 10 pixels high.
{
  const at = (kind, talking, level, now, view) => ctx.ftBounce.at(view, { height_px: 10, duration_ms: 100, kind }, talking, level, now);
  const round = (r) => `${Math.round(r.jump)}${r.moving ? " moving" : ""}`;
  const fresh = () => ({ talkStartedAt: 0 });
  say("start: top of the jump", round(at(undefined, true, undefined, 50, fresh())), "10 moving");
  say("start: a frame begun just before the speech event waits for it", round(at("start", true, undefined, -8, fresh())), "0 moving");
  const mood = (now) => round(ctx.ftBounce.onMood({ moodJumpAt: 0, manifest: { canvas: { height: 1080 } } }, { bounce_on_mood: true }, now));
  say("mood: a frame begun just before the change waits for it", mood(-8), "0 moving");
  say("mood: top of the jump", mood(125), "12 moving");
  say("mood: still after it", mood(300), "0");
  say("start: still after it", round(at("start", true, undefined, 250, fresh())), "0");
  say("rhythm: top of the third jump", round(at("rhythm", true, undefined, 250, fresh())), "10 moving");
  const r = fresh();
  at("rhythm", true, undefined, 260, r);
  say("rhythm: finishes the jump after speech stops", round(at("rhythm", false, undefined, 270, r)), "8 moving");
  say("rhythm: then stands", round(at("rhythm", false, undefined, 400, r)), "0");
  say("loudness without a level jumps once", round(at("loudness", true, undefined, 50, fresh())), "10 moving");
  const l = fresh();
  for (let ms = 0; ms <= 1000; ms += 16) at("loudness", true, 0.6, ms, l);
  say("loudness: stands at the level", round(at("loudness", true, 0.6, 1016, l)), "6");
  for (let ms = 1016; ms <= 2000; ms += 16) at("loudness", false, 0.6, ms, l);
  say("loudness: down when quiet", round(at("loudness", false, 0.6, 2016, l)), "0");
}

// A tracked face (face.js): shut eyes show the blink frame at once, an open mouth talks
// without a sound, the avatar leans; a face not seen for a second counts no more.
{
  t.setPresence({ active: true, in_voice: ["1"] }); t.setSpeaking([]);
  const v = framesView(["idle", "talk", "blink", "talk_blink"]);
  v.manifest.canvas = { width: 200, height: 400 };
  t.ftFace.heard({ fluxer_user_id: "1", eyes_shut: true, mouth_open: null, x: 1, y: 0, tilt: 10 }, 0);
  t.animate(v, "1", 10);
  say("face: shut eyes blink", shown(v), "blink");
  say("face: leans and tilts", v.canvas.style.transform.includes("translate(8px, 0px)") && v.canvas.style.transform.includes("rotate(10deg)"), true);
  t.ftFace.heard({ fluxer_user_id: "1", eyes_shut: false, mouth_open: true, x: 0, y: 0, tilt: 0 }, 20);
  t.animate(v, "1", 30);
  say("face: an open mouth talks", shown(v), "talk");
  say("face: straight again", v.canvas.style.transform, "translate(0px, 0px) scale(1)");
  t.animate(v, "1", 1500);
  say("face: an old face counts no more", shown(v), "idle");
}

// Parts with a `look` follow the mouse pointer where the server sends it, and the head while a
// face is seen; a part with none stays put.
{
  t.setPresence({ active: true, in_voice: ["2"] }); t.setSpeaking([]);
  const eyes = { id: "eyes", look: { x_px: 10, y_px: -4, turn_deg: 6 } };
  const body = { id: "body" };
  const view = { manifest: { effects: {}, canvas: { width: 100, height: 100 } }, canvas: el("div"), root: el("div"), scale: 1, nextBlinkAt: 1e9, blinkUntil: 0, talkStartedAt: -1e9, moving: false,
    parts: [[body, [body]], [eyes, [eyes]]].map(([part, chain]) => { const img = el("img"); return { part, img, chain }; }) };
  t.ftFace.pointed({ fluxer_user_id: "2", x: 1, y: 0.5 });
  t.animate(view, "2", 10);
  say("look: the eyes follow the mouse", view.parts[1].img.style.transform.startsWith("translate(10px, -2px) rotate(6deg)"), true);
  say("look: the body stays", view.parts[0].img.style.transform.startsWith("translate(0px, 0px) rotate(0deg)"), true);
  t.ftFace.heard({ fluxer_user_id: "2", eyes_shut: null, mouth_open: null, x: -0.5, y: 0, tilt: 0 }, 2000);
  t.animate(view, "2", 2010);
  say("look: a seen face wins over the mouse", view.parts[1].img.style.transform.startsWith("translate(-5px, 0px) rotate(-3deg)"), true);
}

// A look that tilts as the point goes down, and one that keeps the point inside a circle.
{
  const look = (l, at) => JSON.stringify(t.ftFace.partLook(l, at));
  say("look: a tilt turns the part as the point goes down", look({ turn_deg: 10, tilt_deg: 20 }, { x: 0.5, y: 0.5 }), JSON.stringify({ dx: 0, dy: 0, turn: 15, grow: 0 }));
  const corner = t.ftFace.partLook({ x_px: 10, y_px: 10, round: true }, { x: 1, y: 1 });
  say("look: round keeps a corner as far out as a side", Math.hypot(corner.dx, corner.dy).toFixed(3), "10.000");
  say("look: bigger to the right and at the bottom", t.ftFace.partLook({ grow_x: 0.2, grow_y: -0.1 }, { x: 1, y: 0.5 }).grow.toFixed(2), "0.15");
  say("look: bigger either way with grow_even", t.ftFace.partLook({ grow_x: 0.2, grow_y: 0.1, grow_even: true }, { x: -1, y: -0.5 }).grow.toFixed(2), "0.25");
  say("look: inside the circle round changes nothing", look({ x_px: 10, round: true }, { x: 0.5, y: 0 }), JSON.stringify({ dx: 5, dy: 0, turn: 0, grow: 0 }));
}

// The squash on a blink: down to 1 / 1.2 at once, up to 1.2 after a quarter second, back to 1.
{
  const view = { blinkAt: 1000 };
  const height = (now) => {
    const s = ctx.ftBounce.squish(view, 0.2, now);
    return `${s.height.toFixed(3)}${s.moving ? " moving" : ""}`;
  };
  say("squish: squeezed as the blink starts", height(1000), "0.833 moving");
  say("squish: tallest after a quarter second", height(1250), "1.200 moving");
  say("squish: back to the drawn height", height(1350), "1.000");
  say("squish: nothing before the blink", height(999), "1.000");
  say("squish: off without an amount", `${ctx.ftBounce.squish(view, undefined, 1100).height}`, "1");
}

if (!process.exitCode) console.log("overlay voice: all checks passed");
