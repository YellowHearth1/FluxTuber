// Runs the browser's chroma key (assets/chroma.js) on fixed pixels and prints the results as
// JSON, so tools/chroma/reference.py can check them with its own implementation.
// Usage: node tools/chroma/run_chroma.js > out.json
"use strict";
const path = require("path");
const { ftApplyChromaKey } = require(path.join(__dirname, "../../crates/fluxtuber-server/assets/chroma.js"));

const KEYS = [
  { color: "#00ff00", similarity: 0.4, smoothness: 0.08, spill: 0.1 },
  { color: "#0047bb", similarity: 0.2, smoothness: 0.2, spill: 0.3 },
  { color: "#00ff00", similarity: 0, smoothness: 0, spill: 0 },
  { color: "#14be28", similarity: 0.4, smoothness: 0.08, spill: 0.1 },
  { color: "#fafaf5", similarity: 0.4, smoothness: 0.08, spill: 0.1 },
];
const PIXELS = [
  [0, 255, 0, 255], [0, 128, 0, 255], [40, 200, 60, 255], [90, 180, 80, 200],
  [255, 200, 160, 255], [230, 40, 40, 255], [0, 71, 187, 255], [30, 90, 210, 128],
  [255, 255, 255, 255], [0, 0, 0, 255], [128, 128, 128, 255], [0, 255, 0, 0],
  [244, 244, 236, 255], [15, 150, 35, 255], [250, 205, 170, 255], [255, 225, 205, 255],
];

const results = [];
for (const key of KEYS) {
  const data = new Uint8ClampedArray(PIXELS.flat());
  ftApplyChromaKey(data, key);
  for (let i = 0; i < PIXELS.length; i++) {
    results.push({ key, input: PIXELS[i], output: Array.from(data.slice(i * 4, i * 4 + 4)) });
  }
}
process.stdout.write(JSON.stringify(results));
