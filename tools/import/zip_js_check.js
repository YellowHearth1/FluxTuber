// Writes a zip with the browser's packer (assets/zip.js) so Python's zipfile can check it.
// Usage: node tools/import/zip_js_check.js <output.zip>
"use strict";
const fs = require("fs");
const path = require("path");
const { ftZipStored } = require(path.join(__dirname, "../../crates/fluxtuber-server/assets/zip.js"));

const files = [
  { name: "layers.xml", bytes: new TextEncoder().encode("<Config></Config>") },
  { name: "Голова.png", bytes: Uint8Array.from({ length: 300 }, (_, i) => (i * 7) & 0xff) },
  { name: "empty.png", bytes: new Uint8Array(0) },
];
fs.writeFileSync(process.argv[2], ftZipStored(files));
