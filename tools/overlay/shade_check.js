// Checks the maths of leaning pictures (assets/shade.js) in node: the top row turns the most,
// the bottom row not at all, round the given point, in the picture's own shares of width and
// height. Usage:
//   node tools/overlay/shade_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");
const ftShade = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "shade.js"));

const near = (a, b, what, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${what}: ${a} vs ${b}`);
const apply = (m, [x, y]) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];

const twist = { deg: 10, period_ms: 2000, x: 0.5, y: 1 };
near(ftShade.topAngle(twist, 0), 0, "still at the start");
near(ftShade.topAngle(twist, 0.5), (10 * Math.PI) / 180, "a quarter swing");
near(ftShade.topAngle(twist, 1.5), (-10 * Math.PI) / 180, "three quarters");

// Unturned, every band draws the picture as it is.
for (const { m } of ftShade.bands(40, 100, twist, 0)) [1, 0, 0, 1, 0, 0].forEach((v, i) => near(m[i], v, "as drawn"));

const angle = 0.3;
const out = ftShade.bands(40, 100, twist, angle);
assert.strictEqual(out.length, 21, "half a degree apart at most, for a 10° swing");
assert.strictEqual(ftShade.bands(40, 40, twist, angle).length, 10, "a band every 4 rows");
assert.deepStrictEqual([out[0].y0, out[20].y1], [0, 100], "the bands cover the picture");
// The point it turns round stays put in every band.
for (const { m } of out) {
  const [x, y] = apply(m, [20, 100]);
  near(x, 20, "turning point x");
  near(y, 100, "turning point y");
}
// The top band turns almost all the way, the bottom one hardly at all.
const turned = (m) => Math.atan2(m[1] * 40 / 100, m[0]);
near(turned(out[0].m), angle * (1 - 0.5 / 21), "top band");
near(turned(out[20].m), angle * (0.5 / 21), "bottom band");
// A positive turn is clockwise, so the top leans right: by the sine of its turn times the
// picture's width, as the turn is in shares of width and height.
const [topX] = apply(out[0].m, [20, 0]);
near(topX, 20 + Math.sin(angle * (1 - 0.5 / 21)) * 40, "the top leans right", 1e-6);
assert.strictEqual(ftShade.bands(40, 1000, { ...twist, deg: 80 }, angle).length, 64, "never more than 64 bands");
// The canvas has room for the lean on every side.
assert.strictEqual(ftShade.room(20, 100, { deg: 20 }), Math.ceil(100 * Math.sin((20 * Math.PI) / 180)) + 1);
console.log("leaning pictures: all checks passed");
