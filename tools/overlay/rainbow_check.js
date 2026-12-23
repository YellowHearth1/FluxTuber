// Checks the rainbow colours of the overlay (assets/tint.js) in node: the same colours as
// fluxtuber_format::manifest::rainbow_at for the same moments. Usage:
//   node tools/overlay/rainbow_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

const { ftRainbowAt } = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "tint.js"));

// The same table as the Rust test `rainbow_goes_round_the_colours`.
const round = 6000;
const expected = [
  [0, [255, 0, 0]],
  [250, [255, 64, 0]],
  [1000, [255, 255, 0]],
  [3000, [0, 255, 255]],
  [5750, [255, 0, 64]],
  [6000, [255, 0, 0]],
  [-1000, [255, 0, 255]],
];
for (const [ms, colour] of expected) assert.deepStrictEqual(ftRainbowAt(round, ms), colour, `at ${ms} ms`);
console.log("overlay rainbow: all checks passed");
