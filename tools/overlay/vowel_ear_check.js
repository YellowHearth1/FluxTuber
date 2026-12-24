// Checks how the microphone page hears vowels (assets/vowel-ear.js) in node, on voices made up
// here: a buzz at the pitch of a voice sent through three resonances of a mouth (the formants of
// each vowel, from textbook averages). F1 and F2 must come out near the ones put in, and the
// nearest vowel must be the right one, for low and high voices, with some noise on top.
// Usage: node tools/overlay/vowel_ear_check.js crates/fluxtuber-server/assets
"use strict";
const assert = require("assert");
const path = require("path");

const ear = require(path.resolve(process.argv[2] || "crates/fluxtuber-server/assets", "vowel-ear.js"));

// F1, F2, F3 of each vowel for a grown man's voice; a higher voice has them about 15 % higher.
const MOUTHS = { a: [730, 1090, 2440], i: [270, 2290, 3010], u: [300, 870, 2240], e: [530, 1840, 2480], o: [570, 840, 2410] };

// A made-up vowel: `size` samples at `rate` of a buzz at `pitch` Hz through the three formants,
// with a little noise. The noise comes from a fixed sequence, so every run is the same.
function voice(formants, pitch, rate, size, noise) {
  const warm = 4000;
  let x = new Float64Array(warm + size);
  for (let t = 0; t < x.length; t += rate / pitch) x[Math.floor(t)] = 1;
  formants.forEach((hz, i) => {
    const r = Math.exp((-Math.PI * [60, 90, 120][i]) / rate);
    const turn = (2 * Math.PI * hz) / rate;
    const y = new Float64Array(x.length);
    for (let n = 0; n < x.length; n++) y[n] = (1 - r) * x[n] + 2 * r * Math.cos(turn) * (y[n - 1] || 0) - r * r * (y[n - 2] || 0);
    x = y;
  });
  const out = x.slice(warm);
  let peak = 0;
  for (const v of out) peak = Math.max(peak, Math.abs(v));
  let seed = 12345;
  return Array.from(out, (v) => {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return (0.3 * v) / peak + noise * (seed / 2147483648 - 0.5);
  });
}

// Low and middle voices are heard right with the usual F1 and F2. A high voice has its
// harmonics so far apart that F1 comes out high (u then sits near o), which is why the page lets
// the streamer store their own vowels: stored from the same voice a little lower and higher,
// every vowel is heard right again.
let checked = 0;
for (const rate of [48000, 44100]) {
  for (const [pitch, higher] of [[110, 1], [130, 1], [220, 1.15]]) {
    const at = (vowel, p) => ear.formants(voice(MOUTHS[vowel].map((hz) => hz * higher), p, rate, 1024, 0.01), rate);
    const mine = higher > 1
      ? Object.fromEntries(Object.keys(MOUTHS).map((v) => [v, ear.middle([at(v, pitch - 10), at(v, pitch), at(v, pitch + 10)])]))
      : null;
    for (const [vowel, mouth] of Object.entries(MOUTHS)) {
      const put = mouth.map((hz) => hz * higher);
      const f = at(vowel, pitch + (mine ? 5 : 0));
      const what = `${vowel} at ${pitch} Hz, ${rate} Hz: ${JSON.stringify(f)}`;
      assert.ok(f, `no formants for ${what}`);
      assert.ok(Math.abs(f[0] / put[0] - 1) < (mine ? 0.45 : 0.25), `F1 ${what}`);
      assert.ok(Math.abs(f[1] / put[1] - 1) < 0.15, `F2 ${what}`);
      assert.strictEqual(ear.nearest(f, mine), vowel, what);
      checked++;
    }
  }
}

// Silence has no formants, and something far from every vowel is no vowel.
assert.strictEqual(ear.formants(new Array(1024).fill(0), 48000), null);
assert.strictEqual(ear.nearest([1000, 3000]), null);
assert.strictEqual(ear.nearest(null), null);
// The streamer's own vowels win over the defaults.
assert.strictEqual(ear.nearest([700, 1500]), "a", "nearest to a by default");
assert.strictEqual(ear.nearest([700, 1500], { e: [690, 1480] }), "e", "this voice's e");
assert.deepStrictEqual(ear.middle([[300, 2000], [500, 900], [400, 1500]]), [400, 1500]);
assert.strictEqual(ear.middle([]), null);
console.log(`vowel ear: all checks passed (${checked} voices)`);
