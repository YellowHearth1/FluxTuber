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

// With no drawn box in the file, the overlay measures one from the avatar's own pictures
// (SPEC §4): parts by their rectangles, frames by their see-through pixels.
function measured(kind, pictures, alphaRows) {
  const rect = (left, top, width, height) => () => ({ left, top, width, height });
  const root = new FakeNode("div");
  root.getBoundingClientRect = rect(100, 0, 400, 500);
  const canvas = new FakeNode("div");
  root.append(canvas);
  const imgs = pictures.map(([l, t, w, h, hidden]) => {
    const img = new Image();
    img.src = `pic-${l}-${t}`;
    img.naturalWidth = 8;
    img.naturalHeight = 8;
    img.style.display = hidden ? "none" : "";
    img.getBoundingClientRect = rect(l, t, w, h);
    img.closest = () => null;
    return img;
  });
  canvas.querySelectorAll = () => imgs;
  const bare = { ...manifest, anchors: undefined };
  const v = { root, canvas, manifest: bare, parts: [] };
  if (kind === "frames") v.frames = { idle: imgs[0] };
  ftCostumes.attach(v, urls, show, () => {});
  global.document.createElement = (tag) => {
    const node = new FakeNode(tag);
    // An 8 × 8 picture whose rows 2 to 5 have pixels in columns 2 to 5.
    node.getContext = () => ({
      drawImage() {},
      getImageData: (x, y, w, h) => {
        const data = new Uint8ClampedArray(w * h * 4);
        for (const [row, from, to] of alphaRows) for (let c = from; c <= to; c++) data[(row * w + c) * 4 + 3] = 255;
        return { data };
      },
    });
    return node;
  };
  const drawn = v.root.ftAvatar.points().drawn;
  global.document.createElement = (tag) => new FakeNode(tag);
  return drawn;
}
const near = (a, b) => Object.keys(b).every((k) => Math.abs(a[k] - b[k]) < 1e-9);
const parts = measured("rig", [[200, 100, 100, 50], [150, 200, 50, 100], [100, 0, 400, 500, true]], []);
assert.ok(near(parts, { x: 0.125, y: 0.2, w: 0.375, h: 0.4 }), JSON.stringify(parts));
const frames = measured("frames", [[100, 0, 400, 500]], [[2, 2, 5], [5, 2, 5]]);
assert.ok(near(frames, { x: 0.25, y: 0.25, w: 0.5, h: 0.5 }), JSON.stringify(frames));
assert.strictEqual(ftCostumes.points(manifest).drawn.x, 0.1, "the file's own box still wins");

console.log("costumes: all checks passed");
