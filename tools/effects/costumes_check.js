// Checks the avatar side of effects (assets/costumes.js) without a browser: the avatar's own
// points as fractions, finding a costume by name with the effect's pictures as fallback, part
// costumes by id or name, colour filters, wearing and taking off, and the frame fallbacks.
// Run: node tools/effects/costumes_check.js
"use strict";

const assert = require("assert");

class FakeNode {
  constructor(tag) { this.tag = tag; this.children = []; this.parent = null; this.style = {}; this.src = ""; }
  append(...nodes) { for (const n of nodes) { n.parent = this; this.children.push(n); } }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this); this.parent = null; }
}
global.document = { createElement: (tag) => new FakeNode(tag) };
global.Image = class extends FakeNode { constructor() { super("img"); } };

const ftCostumes = require("../../crates/fluxtuber-server/assets/costumes.js");

const manifest = {
  canvas: { width: 400, height: 500 },
  avatar: { kind: "rig", parts: [] },
  anchors: { face: { x: 100, y: 250 }, hit_box: { x: 40, y: 50, w: 320, h: 400 } },
  costumes: [
    { name: "frog", frames: { idle: "images/frog.png", talk: "images/frog-talk.png" } },
    { name: "crown", parts: { hat: "images/crown.png" } },
  ],
};

// Points become fractions of the avatar box; missing ones stay unset for the guesses.
assert.deepStrictEqual(ftCostumes.points(manifest), {
  anchors: { face: { x: 0.25, y: 0.5 } },
  drawn: { x: 0.1, y: 0.1, w: 0.8, h: 0.8 },
});
assert.strictEqual(ftCostumes.points({ canvas: { width: 1, height: 1 } }), null);

function view() {
  const root = new FakeNode("div");
  const canvas = new FakeNode("div");
  root.append(canvas);
  const hat = new Image();
  hat.src = "own-hat";
  return { root, canvas, manifest, parts: [{ part: { id: "hat", name: "Капелюх" }, img: hat }] };
}
const urls = { avatar: (p) => `avatar/${p}`, effect: (id, p) => `effect/${id}/${p}` };
const loaded = [];
const show = (img, url, keyed) => { loaded.push([url, keyed]); img.src = url; };

// The avatar's own costume by name, keyed like the avatar's own pictures.
const v = view();
let redraws = 0;
ftCostumes.attach(v, urls, show, () => redraws++);
assert.ok(v.root.ftAvatar.wear({ source: { from: "avatar", costume: "frog" }, fallback: "skip" }, "fx"));
assert.deepStrictEqual(loaded, [["avatar/images/frog.png", true], ["avatar/images/frog-talk.png", true]]);
assert.strictEqual(v.canvas.children.length, 1, "frog frames sit on the avatar's canvas");
assert.strictEqual(ftCostumes.frameFor(v.costume.frames, true, false), v.costume.frames.talk, "no talk_blink: talk");
assert.strictEqual(ftCostumes.frameFor(v.costume.frames, false, false), v.costume.frames.idle, "no blink: idle");

// A part costume replaces the hat and gives it back afterwards; the frog comes off first.
assert.ok(v.root.ftAvatar.wear({ source: { from: "avatar", costume: "crown" } }, "fx"));
assert.strictEqual(v.canvas.children.length, 0, "the frog is gone");
assert.strictEqual(v.parts[0].img.src, "avatar/images/crown.png");
v.root.ftAvatar.takeOff();
assert.strictEqual(v.parts[0].img.src, "own-hat");
assert.strictEqual(v.costume, null);
assert.strictEqual(redraws, 3);

// No such costume: skip, or the effect's own pictures in the drawn box.
const missing = { source: { from: "avatar", costume: "cat" }, frames: { idle: "images/cat.png" }, fit: "avatar_box" };
assert.ok(!v.root.ftAvatar.wear({ ...missing, fallback: "skip" }, "fx"));
assert.ok(v.root.ftAvatar.wear({ ...missing, fallback: "effect_frames" }, "fx"));
const holder = v.root.children.find((c) => c.tag === "div" && c !== v.canvas);
assert.ok(holder && holder.style.cssText.includes("left:10%"), "fitted into the drawn box");
assert.strictEqual(holder.children[0].src, "effect/fx/images/cat.png");
v.root.ftAvatar.takeOff();

// Parts named by the editor's name; filters from plain numbers only.
const byName = ftCostumes.look(view(), { source: { from: "parts", parts: { "Капелюх": "images/top.png" } } }, { avatar: urls.avatar, effect: (p) => `e/${p}` });
assert.deepStrictEqual(byName, { parts: { hat: "e/images/top.png" } });
assert.strictEqual(ftCostumes.filterOf({ hue_deg: 120, saturate: 1.5, invert: "$x" }), "hue-rotate(120deg) saturate(1.5)");
assert.strictEqual(ftCostumes.look(view(), { source: { from: "filter" } }, urls), null);

console.log("costumes: all checks passed");
