// Checks the maths of parts that bend (assets/bend.js) without a browser: where a picture
// bends, that a chain at rest draws the picture as it is, and that the joints straighten again,
// sag under gravity, lag when the part moves, keep within their angle and wag on their own.
// Run: node tools/overlay/bend_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");
const ftBend = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "bend.js"));

const close = (a, b, what, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${what}: ${a} vs ${b}`);
const still = null;
const DOWN = Math.PI / 2;

// Runs the chain for `ms` milliseconds in 4 ms steps; the first step may move the part.
function run(chain, shape, bend, ms, firstMove = still, down = DOWN, from = 0) {
  for (let t = 0; t < ms; t += 4) chain = ftBend.step(chain, shape, bend, t === 0 ? firstMove : still, down, (from + t + 4) / 1000, 4);
  return chain;
}

// A tail hanging down from its top middle.
const tail = ftBend.layout(20, 100, 10, 0, 5);
assert.deepStrictEqual(tail.along, [0, 1], "bends towards the far edge");
assert.deepStrictEqual([tail.length, tail.across], [100, [-10, 10]]);
assert.ok(tail.box.x <= 10 - 100 && tail.box.w >= 200 && tail.box.y <= -100, "room to swing to either side");
// A picture whose pivot is near its right edge bends to the left.
assert.deepStrictEqual(ftBend.layout(100, 20, 90, 10, 4).along, [-1, 0]);

// At rest every piece draws its own part of the picture unchanged.
const atRest = ftBend.rest(tail, {});
for (const { src, dst } of ftBend.pieces(tail, atRest)) {
  const m = ftBend.affine(src, dst);
  [1, 0, 0, 1, 0, 0].forEach((v, i) => close(m[i], v, "identity"));
}
// The affine map takes each corner where it belongs.
const m = ftBend.affine([[0, 0], [1, 0], [0, 1]], [[5, 5], [5, 7], [3, 5]]);
const apply = ([x, y]) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
assert.deepStrictEqual(apply([1, 0]), [5, 7]);
assert.deepStrictEqual(apply([0, 1]), [3, 5]);

// Left alone it stays straight and soon asks for no more frames.
let chain = run(atRest, tail, {}, 200);
assert.ok(chain.still, "a straight chain is still");
close(chain.joints[5][0], 10, "tip x", 1e-3);
close(chain.joints[5][1], 100, "tip y", 1e-3);

// Moved 30 pixels to the right at once, the tail is left behind, then hangs straight again.
const right = (x, y) => [x - 30, y];
chain = run(atRest, tail, {}, 4, right);
assert.ok(chain.joints[5][0] < 10 - 5, `the tip lags behind: ${chain.joints[5][0]}`);
chain = run(chain, tail, {}, 3000);
close(chain.joints[5][0], 10, "back under the pivot", 0.1);
assert.ok(chain.still, "and still again");

// No joint bends further than max_deg, however hard it is pushed.
chain = run(atRest, tail, { max_deg: 10 }, 4, (x, y) => [x - 500, y]);
for (let i = 1; i < chain.angles.length; i++) {
  assert.ok(Math.abs(chain.angles[i] - chain.angles[i - 1]) <= (10 * Math.PI) / 180 + 1e-9, "within its angle");
}

// A tail sticking out to the right sags under gravity, then rests.
const flag = ftBend.layout(100, 20, 0, 10, 6);
chain = run(ftBend.rest(flag, {}), flag, { gravity: 0.5 }, 4000);
assert.ok(chain.joints[6][1] > 10 + 20, `the tip sags: ${chain.joints[6][1]}`);
assert.ok(chain.still, "a sagging tail comes to rest");
// Turned upside down, down is the other way: it sags the other way.
chain = run(ftBend.rest(flag, {}), flag, { gravity: 0.5 }, 4000, still, -DOWN);
assert.ok(chain.joints[6][1] < 10 - 20, "the other way when turned over");

// A wagging tail keeps moving and swings to both sides.
let low = Infinity, high = -Infinity;
chain = ftBend.rest(tail, {});
const wag = { wag: { deg: 20, period_ms: 800 } };
for (let t = 0; t < 2000; t += 4) {
  chain = ftBend.step(chain, tail, wag, still, DOWN, t / 1000, 4);
  low = Math.min(low, chain.joints[5][0]);
  high = Math.max(high, chain.joints[5][0]);
}
assert.ok(!chain.still, "a wagging tail never rests");
assert.ok(low < 0 && high > 20, `swings both ways: ${low} to ${high}`);

// A curl bends it at rest by the same angle at every joint.
const curled = ftBend.rest(tail, { curl_deg: 10 });
close(curled.angles[4] - curled.angles[0], (40 * Math.PI) / 180, "curl adds up");

// A far end tied to another part: the tip sits on the target, every joint keeps its length, and
// a target farther than the part is long stretches it straight.
{
  const shape = ftBend.layout(20, 100, 10, 0, 5);
  const chain = ftBend.rest(shape, {});
  const near = ftBend.pin(chain, shape, [60, 50]);
  close(near.joints[5][0], 60, "tip x", 0.5);
  close(near.joints[5][1], 50, "tip y", 0.5);
  close(near.joints[0][0], 10, "root stays", 1e-9);
  for (let i = 0; i < 5; i++) {
    const [a, b] = [near.joints[i], near.joints[i + 1]];
    close(Math.hypot(b[0] - a[0], b[1] - a[1]), 20, `joint ${i} keeps its length`, 0.01);
  }
  const far = ftBend.pin(chain, shape, [10, 300]);
  close(far.joints[5][1], 300, "stretched to the target");
  close(far.joints[2][1], 120, "evenly");
  assert.strictEqual(far.angles.length, 5);
}

console.log("bending parts: all checks passed");
