// Checks the timing of sprite sheets in the overlay (assets/sheets.js) in node: which frame
// shows when, when the next one is due, and which sheets can be played. Usage:
//   node tools/overlay/sheets_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

const sheets = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "sheets.js"));

const looping = { columns: 4, rows: 1, fps: 10 };
assert.deepStrictEqual([0, 99, 100, 350, 400].map((ms) => sheets.index(looping, ms)), [0, 0, 1, 3, 0]);
assert.strictEqual(sheets.nextChange(looping, 350), 50);

const once = { ...looping, once: true };
assert.strictEqual(sheets.index(once, 1000), 3, "a sheet played once stays on its last frame");
assert.strictEqual(sheets.nextChange(once, 1000), Infinity, "and needs no more frames");

const still = { columns: 2, rows: 2, fps: 0, frame: 3 };
assert.strictEqual(sheets.index(still, 5000), 3, "fps 0 shows the chosen frame");
assert.strictEqual(sheets.nextChange(still, 5000), Infinity);
assert.strictEqual(sheets.count(still), 4);

assert.ok(sheets.valid({ columns: 2 }), "rows default to one");
assert.ok(!sheets.valid({ columns: 1 }), "one frame is just a picture");
assert.ok(!sheets.valid({ columns: 65, rows: 1 }));
assert.ok(!sheets.valid(null));

console.log("overlay sprite sheets: all checks passed");
