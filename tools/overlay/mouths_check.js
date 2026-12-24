// Checks which talking mouth the overlay shows (assets/mouths.js) in node: vowel mouths take
// the place of the plain talking mouth while their vowel is heard, the scream mouth takes the
// place of both, and an avatar drawn only with vowel mouths still talks without a vowel.
// Usage: node tools/overlay/mouths_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

const ftMouths = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "mouths.js"));

const view = (...parts) => ({ parts: parts.map((part) => ({ part })) });
const closed = { id: "closed", mouth: "closed" };
const open = { id: "open", mouth: "open" };
const a = { id: "a", mouth: "open", vowel: "a" };
const o = { id: "o", mouth: "open", vowel: "o" };
const scream = { id: "scream", mouth: "open", scream: "open" };
const shown = (v, talking, heard, loud = false) => {
  const screaming = ftMouths.screams(v, loud);
  const picked = ftMouths.pick(v, talking, heard);
  return v.parts.map(({ part }) => part).filter((p) => ftMouths.shows(p, picked, screaming)).map((p) => p.id);
};

// A plain avatar is not touched: the overlay's other rules decide about open and closed.
const plain = view(closed, open);
assert.deepStrictEqual(shown(plain, true, "a"), ["closed", "open"], "no vowel mouths");

const full = view(closed, open, a, o, scream);
assert.deepStrictEqual(shown(full, false, null), ["closed", "open", "scream"], "quiet: no vowel mouth");
assert.deepStrictEqual(shown(full, true, "o"), ["closed", "o", "scream"], "the o mouth in place of the plain one");
assert.deepStrictEqual(shown(full, true, "i"), ["closed", "open", "scream"], "no mouth for i: the plain one");
assert.deepStrictEqual(shown(full, true, null), ["closed", "open", "scream"], "no vowel heard: the plain one");
assert.deepStrictEqual(shown(full, true, "a", true), ["closed", "scream"], "a scream hides every talking mouth");

// Drawn only with vowel mouths: talking without a vowel shows the a mouth.
const vowelsOnly = view(closed, o, a);
assert.deepStrictEqual(shown(vowelsOnly, true, null), ["closed", "a"], "falls back to a");
assert.deepStrictEqual(shown(view(closed, o), true, "e"), ["closed", "o"], "or the first one");
// Without a scream mouth, screaming keeps the talking mouth.
assert.deepStrictEqual(shown(view(open, a), true, "a", true), ["a"], "no scream mouth: keep talking");
console.log("overlay mouths: all checks passed");
