// Checks the overlay's effect player without a browser: every built-in effect file plays and
// cleans up, effects on one avatar wait for each other, different avatars play together,
// "stop all" ends what runs and drops what waits, and unknown effects do nothing.
// Run: node tools/effects/effects_check.js
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");

const BUILTIN = path.join(__dirname, "../../docs/effects/builtin");
const files = new Map(
  fs.readdirSync(BUILTIN)
    .filter((f) => f.endsWith(".json"))
    .map((f) => [f.slice(0, -5), JSON.parse(fs.readFileSync(path.join(BUILTIN, f), "utf8"))]),
);

// The server's GET /api/effects/{id}: the effect file, or 404.
const fetched = [];
global.fetch = async (url) => {
  fetched.push(url);
  const m = /^\/api\/effects\/([^/?]+)$/.exec(url);
  const file = m && files.get(decodeURIComponent(m[1]));
  return { ok: !!file, json: async () => structuredClone(file) };
};

// The smallest DOM the effects code touches. The player ends an effect on its own timer, so
// animations only need to exist and be cancellable.
let animationsMade = 0;
class FakeAnimation {
  constructor(owner) {
    this.owner = owner;
    this.cancelled = false;
    animationsMade++;
  }
  cancel() { this.cancelled = true; }
}
class FakeNode {
  constructor(tag) {
    this.tag = tag;
    this.children = [];
    this.parent = null;
    this.style = {};
    this.attributes = {};
    this.isConnected = true;
    this.offsetWidth = 200;
    this.offsetHeight = 240;
  }
  setAttribute(k, v) { this.attributes[k] = String(v); }
  append(...nodes) { for (const n of nodes) { if (typeof n === "object") { n.parent = this; this.children.push(n); } } }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this); this.parent = null; }
  animate() { return new FakeAnimation(this); }
  set textContent(v) { this.text = v; }
}
global.document = {
  createElement: (tag) => new FakeNode(tag),
  createElementNS: (_ns, tag) => new FakeNode(tag),
};

const ftEffects = require("../../crates/fluxtuber-server/assets/effects.js");
const tick = () => new Promise((r) => setImmediate(r));
const captions = (root) => root.children.filter((c) => c.className === "fx-viewer").map((c) => c.text);

(async () => {
  const olya = new FakeNode("div");
  const oleh = new FakeNode("div");

  // Every built-in plays, draws something and removes its own nodes afterwards. Time runs
  // a thousand times faster here.
  ftEffects.configure({ timeScale: 0.001 });
  assert.strictEqual(files.size, 8, "eight built-ins");
  for (const id of files.keys()) {
    const before = animationsMade;
    await ftEffects.play(olya, id, "Ann", true, { seed: 7 });
    assert.ok(animationsMade > before, `${id} animated something`);
    assert.strictEqual(olya.children.length, 0, `${id} cleaned up`);
  }
  const fetchesAfterFirstRound = fetched.length;
  await ftEffects.play(olya, "tomato", "", true, { seed: 7 });
  assert.strictEqual(fetched.length, fetchesAfterFirstRound, "effect files are fetched once");

  // Effects on one avatar wait; another avatar plays at the same time. Real speed now.
  ftEffects.configure({ timeScale: 1 });
  const first = ftEffects.play(olya, "tomato", "Ann", true, { seed: 1 });
  const second = ftEffects.play(olya, "bonk", "Bo", true, { seed: 2 });
  const third = ftEffects.play(oleh, "hearts", "", true, { seed: 3 });
  await tick();
  await tick();
  assert.deepStrictEqual(captions(olya), ["Ann"], "bonk waits for the tomato");
  assert.ok(oleh.children.length > 0, "oleh plays at the same time");
  assert.deepStrictEqual(captions(oleh), [], "no caption without a viewer");

  // Stop all: running effects end, the waiting bonk never starts.
  ftEffects.stopAll();
  await Promise.all([first, second, third]);
  await tick();
  assert.strictEqual(olya.children.length, 0, "olya cleared");
  assert.strictEqual(oleh.children.length, 0, "oleh cleared");

  // Unknown effects do nothing; names can be switched off.
  await ftEffects.play(olya, "explode", "Ann");
  assert.strictEqual(olya.children.length, 0, "unknown effect drew nothing");
  const quiet = ftEffects.play(olya, "pet", "Ann", false);
  await tick();
  await tick();
  assert.deepStrictEqual(captions(olya), [], "names hidden");
  ftEffects.stopAll();
  await quiet;

  // Costumes outlive the effect that put them on, a new one replaces the old, and stop all
  // takes them off. The avatar side is a stub that records what it was asked.
  ftEffects.configure({ timeScale: 0.001 });
  files.set("frog", { id: "frog", layers: [{ kind: "costume", duration_ms: 60000, source: { from: "avatar", costume: "frog" } }] });
  files.set("crown", { id: "crown", layers: [{ kind: "costume", duration_ms: "until_stopped", source: { from: "avatar", costume: "crown" } }] });
  const worn = [];
  olya.ftAvatar = {
    points: () => ({ anchors: { face: { x: 0.25, y: 0.5 } } }),
    wear: (a, effectId) => { worn.push(`${effectId}:${a.source.costume}`); return true; },
    takeOff: () => worn.push("off"),
  };
  await ftEffects.play(olya, "frog", "Ann");
  assert.deepStrictEqual(worn, ["frog:frog"], "the effect ends before its costume does");
  await new Promise((r) => setTimeout(r, 80));
  assert.deepStrictEqual(worn, ["frog:frog", "off"], "60 s later (scaled) the costume comes off");
  await ftEffects.play(olya, "frog", "Ann");
  await ftEffects.play(olya, "crown", "Ann");
  await new Promise((r) => setTimeout(r, 80));
  assert.deepStrictEqual(worn.slice(2), ["frog:frog", "crown:crown"], "a new costume replaces the old one");
  ftEffects.stopAll();
  assert.strictEqual(worn[worn.length - 1], "off", "stop all takes costumes off");

  // After a reload the server's list puts the costume back at once, for what is left of it.
  worn.length = 0;
  await ftEffects.resume(olya, "frog", { seed: 3 }, 20);
  assert.deepStrictEqual(worn, ["frog:frog"], "worn again without waiting for a transition");
  await new Promise((r) => setTimeout(r, 60));
  assert.deepStrictEqual(worn, ["frog:frog", "off"], "and taken off when the time left runs out");
  await ftEffects.resume(olya, "bonk", { seed: 3 }, 20000);
  assert.strictEqual(worn.length, 2, "an effect with no costume puts nothing on");

  // The streamer's per-person choice (SPEC §6.4): another of the person's costumes, or none.
  worn.length = 0;
  await ftEffects.play(olya, "frog", "Ann", false, { costume: { costume: "crown" } });
  assert.deepStrictEqual(worn, ["frog:crown"], "the chosen costume is worn instead");
  ftEffects.stopAll();
  worn.length = 0;
  await ftEffects.play(olya, "frog", "Ann", false, { costume: { skip: true } });
  await new Promise((r) => setTimeout(r, 80));
  assert.deepStrictEqual(worn, [], "a skipped costume puts nothing on");
  await ftEffects.resume(olya, "frog", { seed: 3, costume: { costume: "crown" } }, 20);
  assert.deepStrictEqual(worn, ["frog:crown"], "a reload keeps the chosen costume");
  await ftEffects.resume(olya, "bonk", { seed: 3, costume: { costume: "crown" } }, 20000);
  assert.strictEqual(worn.length, 1, "a choice adds no costume to an effect without one");
  // A hit knocks the avatar's own parts that can be hit, away from the thrower and back.
  const knocked = [];
  const hat = new FakeNode("img");
  hat.animate = (frames, options) => { knocked.push({ frames, options }); return new FakeAnimation(hat); };
  olya.ftAvatar = { ...olya.ftAvatar, hits: () => [{ img: hat, hit: { push_px: 20, turn_deg: 15, duration_ms: 300 }, own: true }] };
  ftEffects.configure({ timeScale: 0.001 });
  await ftEffects.play(olya, "tomato", "Ann", false, { seed: 3, hits: { 0: [true] } });
  await new Promise((r) => setTimeout(r, 40));
  assert.strictEqual(knocked.length, 1, "the hat was knocked once");
  assert.ok(/translate\(-?20px, 0px\) rotate\(-?15deg\)/.test(knocked[0].frames[1].transform), JSON.stringify(knocked[0]));
  assert.strictEqual(knocked[0].options.duration, 300);
  knocked.length = 0;
  await ftEffects.play(olya, "tomato", "Ann", false, { seed: 3, hits: { 0: [false] } });
  await new Promise((r) => setTimeout(r, 40));
  assert.strictEqual(knocked.length, 0, "a miss knocks nothing");
  console.log("effects player: all checks passed");
})().catch((e) => { console.error(e); process.exit(1); });
