// Checks the rest of a talking jump in the overlay (assets/bounce.js) in node: the sideways
// move, the turn and the growth follow the jump's height this frame. Usage:
//   node tools/overlay/bounce_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

global.window = {};
require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "bounce.js"));
const { sway } = window.ftBounce;
const canvas = { width: 200, height: 100 };

// A plain jump adds nothing.
assert.deepStrictEqual(sway({ height_px: 40, duration_ms: 300 }, 40, canvas), { dx: 0, turn: "" });
// Halfway up, half the move, half the turn and half the growth.
const b = { height_px: 40, duration_ms: 300, shift_px: 10, turn_deg: 8, grow: 0.2 };
const half = sway(b, 20, canvas);
assert.strictEqual(half.dx, 5);
assert.strictEqual(half.turn, " translate(100px, 100px) rotate(4deg) scale(1.1) translate(-100px, -100px)");
// On the ground nothing moves, and no jump at all gives nothing either.
assert.deepStrictEqual(sway(b, 0, canvas), { dx: 0, turn: "" });
assert.deepStrictEqual(sway(null, 10, canvas), { dx: 0, turn: "" });
console.log("overlay bounce: all checks passed");
