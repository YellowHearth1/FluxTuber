// Checks the effect planner (assets/effects-core.js) in Node: the generator against fixed
// numbers (the same numbers come from a separate Python mulberry32), and every built-in
// effect against what the old hand-written builders drew, so moving the built-ins to effect
// files changed nothing on screen.
//
// Usage: node tools/effects/core_check.js
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "../..");
const core = require(path.join(root, "crates/fluxtuber-server/assets/effects-core.js"));
const builtin = (id) => JSON.parse(fs.readFileSync(path.join(root, "docs/effects/builtin", id + ".json"), "utf8"));

// mulberry32 test vectors (SPEC §6.1); the Rust side must give the same.
const r = core.prng(42);
assert.deepStrictEqual([r(), r(), r()].map((v) => Math.round(v * 1e12) / 1e12), [0.60110375192, 0.448290558998, 0.85246579349]);

const W = 300, H = 400;
const ctx = (extra = {}) => ({ box: { w: W, h: H, left: 500, top: 300 }, stage: { w: 1920, h: 1080 }, seed: 7, ...extra });
// Within half a pixel of the old builders: the files round some of their numbers.
const close = (a, b, what) => assert.ok(Math.abs(a - b) < 0.5, `${what}: ${a} != ${b}`);
const move = (t) => t.match(/translate\(([-\d.]+)(px|%), ([-\d.]+)(px|%)\)/).slice(1).filter((_, i) => i % 2 === 0).map(Number);

// Shake: one motion of the avatar, 700 ms, the old left-right percentages.
let p = core.plan(builtin("shake"), ctx());
assert.strictEqual(p.actions.length, 1);
assert.strictEqual(p.actions[0].options.duration, 700);
assert.deepStrictEqual(p.actions[0].keyframes.map((k) => move(k.transform)[0]), [0, -6, 6, -5, 5, -3, 3, 0]);
assert.strictEqual(p.actions[0].origin, "50% 100%");

// Hearts: seven hearts 120 ms apart, at 0.6 of the height, sized like before.
p = core.plan(builtin("hearts"), ctx());
const hearts = p.actions.filter((a) => a.kind === "sprite");
assert.deepStrictEqual(hearts.map((h) => h.at), [0, 120, 240, 360, 480, 600, 720]);
for (const h of hearts) {
  close(h.top, H * 0.6, "heart top");
  close(h.w, Math.max(16, H * 0.16), "heart size");
  assert.ok(h.left + h.w / 2 >= 0.15 * W - 0.01 && h.left + h.w / 2 <= 0.85 * W + 0.01, "heart x");
  const [x1] = move(h.keyframes[1].transform), [x2] = move(h.keyframes[2].transform);
  close(x2, 2 * x1, "drift goes half-way, then all the way");
  assert.ok(Math.abs(x2) <= 0.15 * W + 0.01);
}
assert.strictEqual(p.length, 720 + 1800);

// Bonk: the hammer where the old builder put it, with its pivot near the handle's end.
p = core.plan(builtin("bonk"), ctx());
const hammer = p.actions.find((a) => a.kind === "sprite");
const hs = Math.max(24, H * 0.4);
close(hammer.left, W / 2 - hs * 0.1, "hammer left");
close(hammer.top, -hs * 0.55, "hammer top");
assert.strictEqual(hammer.origin, "50% 95%");
assert.strictEqual(p.actions.find((a) => a.kind === "motion").keyframes[2].transform, "translate(0%, 0%) rotate(0deg) scale(1.15, 0.75)");

// Pet: the hand over the head, moving in its own size.
p = core.plan(builtin("pet"), ctx());
const hand = p.actions.find((a) => a.kind === "sprite");
const hw = Math.max(24, W * 0.45);
close(hand.w, hw, "hand width");
close(hand.left, W / 2 - hw / 2, "hand left");
close(hand.top, -hw * 0.25, "hand top");
assert.strictEqual(move(hand.keyframes[0].transform)[1], -40);
assert.ok(hand.keyframes[0].transform.includes("%"), "the hand moves in its own size");

// Tomato: flies in from beside, lands on the old aim point, splats, the avatar rocks away.
for (const [hit, seed] of [[true, 3], [false, 3]]) {
  p = core.plan(builtin("tomato"), ctx({ seed, hits: { 0: [hit] } }));
  const fly = p.actions[0];
  const size = Math.max(20, H * 0.22);
  const [sx, sy] = move(fly.keyframes[0].transform);
  const dir = sx < 0 ? 1 : -1;
  if (hit) {
    close(fly.left + size / 2, W / 2, "aim x");
    close(fly.top + size / 2, H * 0.3, "aim y");
    close(Math.abs(sx), W * 0.8 + size, "start beside");
    close(sy, -H * 0.4, "start height");
    const [, my] = move(fly.keyframes[4].transform);
    close(my, -H * 0.5, "top of the arc");
    const splat = p.actions.find((a) => a.kind === "sprite" && a.image === "builtin:splat");
    assert.strictEqual(splat.at, 480);
    close(splat.left + splat.w / 2, W / 2, "splat where it hit");
    const rock = p.actions.find((a) => a.kind === "motion");
    assert.ok(rock.keyframes[1].transform.includes(`rotate(${6 * dir}deg)`), "pushed away from the thrower");
    const knock = p.actions.find((a) => a.kind === "hit");
    assert.deepStrictEqual([knock.at, knock.dir], [480, dir], "parts that can be hit are knocked as it lands");
    assert.strictEqual(p.length, 1600);
  } else {
    const centre = fly.left + fly.w / 2;
    assert.ok(dir > 0 ? centre > W : centre < 0, "a miss passes outside the avatar");
    assert.ok(!p.actions.some((a) => a.image === "builtin:splat"), "no splat on a miss");
    assert.ok(!p.actions.some((a) => a.kind === "hit"), "nothing is knocked on a miss");
    assert.ok(p.actions.some((a) => a.kind === "motion"), "the avatar dodges");
  }
}

// The same seed gives the same play on every overlay.
assert.deepStrictEqual(core.plan(builtin("hearts"), ctx()), core.plan(builtin("hearts"), ctx()));

// Parameters: a rule's override is clamped to the declared range.
const num = core.resolver(builtin("tomato"), { hit_chance: 250 }, () => 0.5);
assert.strictEqual(num("$hit_chance"), 100);

// Texts keep only plain characters and the viewer's name.
assert.strictEqual(core.fill({ uk: "{viewer} кидає!\u0007", en: "x" }, { lang: "uk", viewer: "Оля" }), "Оля кидає!");

// An avatar's own points win over the guesses from the drawn box.
const atFace = builtin("tomato");
atFace.layers[0].aim = { anchor: "face" };
const aimed = core.plan(atFace, ctx({ hits: { 0: [true] }, box: { w: W, h: H, left: 500, top: 300, anchors: { face: { x: 0.25, y: 0.5 } } } }));
const thrown = aimed.actions.find((a) => a.kind === "sprite" && a.image === "builtin:tomato");
close(thrown.left + thrown.w / 2, W * 0.25, "aimed at the avatar's own face, x");
close(thrown.top + thrown.h / 2, H * 0.5, "aimed at the avatar's own face, y");

// Costumes: only the transition counts in the length; until_stopped is the 4-hour safety net.
const wear = (layer) => core.plan({ id: "c", layers: [{ kind: "costume", source: { from: "avatar", costume: "frog" }, ...layer }] }, ctx());
let worn = wear({ duration_ms: 60000, transition: { kind: "puff", ms: 400 } });
assert.strictEqual(worn.length, 400);
assert.deepStrictEqual([worn.actions[0].duration, worn.actions[0].transition], [60000, { kind: "puff", ms: 400 }]);
assert.strictEqual(worn.actions[0].source.costume, "frog");
worn = wear({ duration_ms: "until_stopped" });
assert.deepStrictEqual([worn.length, worn.actions[0].duration, worn.actions[0].transition.kind], [0, 4 * 3600 * 1000, "cut"]);

// A fade in a motion: kept apart from the movement, with offsets filled in, ends at full opacity.
const fading = core.plan({ id: "f", layers: [{ kind: "motion", duration_ms: 900, keyframes: [{ rotate: 5 }, { opacity: 0, offset: 0.25 }, { rotate: 0 }, { opacity: 0.5 }] }] }, ctx()).actions[0];
assert.ok(fading.keyframes.every((k) => k.opacity === undefined), "the movement has no opacity");
assert.deepStrictEqual(fading.fade, [{ offset: 0, opacity: 1 }, { offset: 0.25, opacity: 0 }, { offset: 1, opacity: 0.5 }]);
assert.strictEqual(core.plan(builtin("shake"), ctx()).actions[0].fade, null);

// After a hit that bounces off, the thing springs up and back towards the thrower, lands on the
// stage's bottom edge, bounces there and fades; a miss that falls only drops, on the way it flew.
const after = (kind, hit) => {
  const e = builtin("tomato");
  e.layers[0].projectile_on_hit = { kind: "bounce_off" };
  e.layers[0].projectile_on_miss = { kind };
  const sprite = core.plan(e, ctx({ hits: { 0: [hit] } })).actions.find((a) => a.kind === "sprite" && a.image === "builtin:tomato");
  const impact = sprite.keyframes.findIndex((k) => /translate\(0px, 0px\)/.test(k.transform));
  const frames = sprite.keyframes.slice(impact + 1);
  const floor = 1080 - 300 - (sprite.top + sprite.h / 2) - sprite.h / 2;
  const dir = move(sprite.keyframes[0].transform)[0] < 0 ? 1 : -1;
  return { sprite, frames, floor, dir, ys: frames.map((k) => move(k.transform)[1]), xs: frames.map((k) => move(k.transform)[0]) };
};
const off = after("fall", true);
assert.ok(off.ys[0] < 0 && Math.min(...off.ys) < -off.floor * 0.2, "a bounce off goes up first");
assert.ok(Math.sign(off.xs.at(-1)) === -off.dir, "and back towards the thrower");
close(Math.max(...off.ys), off.floor, "lands on the bottom edge");
assert.ok(off.ys.some((y, i) => i > 0 && off.ys[i - 1] === off.floor && y < off.floor), "bounces on it");
assert.strictEqual(off.frames.at(-1).opacity, 0);
assert.strictEqual(off.frames.at(-1).offset, 1);
const drop = after("fall", false);
assert.ok(drop.ys.every((y) => y >= 0), "a fall never goes up from where it missed");
assert.ok(Math.sign(drop.xs.at(-1)) === drop.dir, "a miss drifts on the way it flew");
close(Math.max(...drop.ys), drop.floor, "a fall lands on the bottom edge");

console.log("effects core: all checks passed");
