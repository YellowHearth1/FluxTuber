// Checks how trailing parts (`drag`) move in the overlay (assets/motion.js) in node: the same
// catching up and stretch as fluxtuber_format::manifest::{follow, Drag::stretch_at}. Usage:
//   node tools/overlay/drag_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

const ftMotion = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "motion.js"));
const near = (a, b, what) => assert.ok(Math.abs(a - b) < 0.01, `${what}: ${a} is not ${b}`);

// The same numbers as the Rust test `a_trailing_part_closes_the_gap_the_same_at_any_frame_rate`.
const one = ftMotion.follow([0, 0], [100, -50], 150, 150);
let many = [0, 0];
for (let i = 0; i < 10; i++) many = ftMotion.follow(many, [100, -50], 15, 150);
near(one[0], many[0], "frame rate x");
near(one[1], many[1], "frame rate y");
assert.ok(Math.abs(one[0] - 63.2) < 0.1, `two thirds after follow_ms: ${one}`);

// The same as `the_stretch_grows_with_the_lag_up_to_a_limit`.
const drag = { follow_ms: 100, stretch: 0.5 };
near(ftMotion.stretchAt(drag, 0), 0, "no lag");
near(ftMotion.stretchAt(drag, -40), 0.2, "40 px behind");
near(ftMotion.stretchAt(drag, 1000), 0.6, "the limit");

// A part that should jump 40 px up stays behind at first and catches up; once a frame, so a
// child asking in the same frame gets the same lag.
const trails = new Map();
const part = { id: "tail", drag };
assert.deepStrictEqual(ftMotion.trail(trails, part, 0, 0, 0), [0, 0], "starts where it is");
const first = ftMotion.trail(trails, part, 0, -40, 16);
assert.ok(first[1] > 30 && first[1] < 40, `behind right after the jump: ${first}`);
assert.deepStrictEqual(ftMotion.trail(trails, part, 0, -40, 16), first, "the same lag in one frame");
let lag = first;
for (let t = 32; t <= 1000; t += 16) lag = ftMotion.trail(trails, part, 0, -40, t);
assert.deepStrictEqual(lag, [0, 0], "caught up and settled");
assert.strictEqual(ftMotion.stretch(part, [0, 0]), "", "no stretch at rest");
assert.strictEqual(ftMotion.stretch(part, [0, 40]), " scale(0.9, 1.2)", "stretch while behind");
assert.strictEqual(ftMotion.stretch({ drag: { follow_ms: 100 } }, [0, 40]), "", "no stretch asked");
// The same as `the_turn_follows_the_lag_up_to_a_limit`.
const turning = { follow_ms: 100, turn: 30 };
near(ftMotion.turnAt(turning, [0, 0]), 0, "no turn at rest");
near(ftMotion.turnAt(turning, [10, 30]), 12, "turns with the lag");
near(ftMotion.turnAt(turning, [0, -20]), -6, "the other way");
near(ftMotion.turnAt(turning, [0, 1000]), 90, "the turn's limit");
near(ftMotion.turnAt(drag, [0, 40]), 0, "no turn asked");
const limited = { follow_ms: 100, turn: 30, turn_min: -76, turn_max: 6 };
near(ftMotion.turnAt(limited, [0, 1000]), 6, "its own limit one way");
near(ftMotion.turnAt(limited, [0, -1000]), -76, "and the other");
near(ftMotion.turnAt(limited, [0, -20]), -6, "inside the limits as before");
// The same as `a_swing_looks_the_same_at_any_frame_rate` and `a_springy_part_swings_past_and_settles`.
const springy = { follow_ms: 150, spring: 0.6 };
const swung = ftMotion.swing([0, 0], [0, 0], [100, -40], 160, springy);
near(swung.at[0], 100.4726, "spring x after 160 ms");
near(swung.at[1], -40.1891, "spring y after 160 ms");
assert.ok(Math.abs(swung.speed[0] - 0.5672) < 0.001, `spring speed: ${swung.speed}`);
const plain = ftMotion.swing([0, 0], [0, 0], [100, 0], 150, { follow_ms: 150 });
near(plain.at[0], ftMotion.follow([0, 0], [100, 0], 150, 150)[0], "no spring is a plain follow");
// A springy part swings past where it belongs, comes back and settles, so the frames stop.
const swingTrails = new Map();
const tail = { id: "tail", drag: { follow_ms: 150, spring: 0.7 } };
ftMotion.trail(swingTrails, tail, 0, 0, 0);
let past = 0;
let settled = null;
for (let t = 16; t <= 4000; t += 16) {
  const l = ftMotion.trail(swingTrails, tail, 0, -40, t);
  past = Math.min(past, l[1]);
  if (settled === null && l[0] === 0 && l[1] === 0) settled = t;
}
assert.ok(past < -5, `it should swing past the jump: ${past}`);
assert.ok(settled !== null && settled < 4000, `it should settle: ${settled}`);
console.log("overlay drag: all checks passed");
