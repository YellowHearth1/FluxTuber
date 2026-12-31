// Checks clipped parts (`clip`) in a real Chromium: a red picture hung on a "shirt" whose right
// half is see-through must show only on the shirt's left half, also when the shirt is turned, and
// everywhere without `clip`. Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990042) and takes the person off the list again at the end. Usage:
//   node tools/browser/clip_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/clip_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990042";
const SIDE = 100;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A 60 × 60 shirt in the middle, green on its left half and see-through on its right, turned by
// `turn` degrees, with a red picture as big as the canvas hung on it, clipped as `how` says:
// `true` to its parent, `false` not, or the fields of the red part (`clip_to`, `clip_invert`).
function avatar(name, how, turn) {
  const pattern = { id: "pattern", parent: "shirt", image: "images/red.png", x: 0, y: 0, pivot_x: 50, pivot_y: 50, z: 1, rotation_deg: -turn };
  if (typeof how === "boolean") pattern.clip = how;
  else Object.assign(pattern, how);
  // Not hung on the shirt, it stands in the canvas's middle on its own.
  if (pattern.parent === null) Object.assign(pattern, { parent: undefined, x: 50, y: 50, rotation_deg: 0 });
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [
      { id: "shirt", image: "images/shirt.png", x: 50, y: 50, pivot_x: 30, pivot_y: 30, z: 0, rotation_deg: turn },
      pattern,
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/shirt.png", bytes: paintedPng(60, 60, (x) => (x < 30 ? [0, 200, 0, 255] : [0, 0, 0, 0])) },
    { name: "images/red.png", bytes: paintedPng(SIDE, SIDE, () => [255, 0, 0, 255]) },
  ]);
}

// The colours at points of the canvas, read from one screenshot so the browser's own
// compositing is what is checked: "red", "green" or "none" (see-through).
async function colours(page, points) {
  const r = await page.$eval("#stage .avatar .canvas", (c) => {
    const b = c.getBoundingClientRect();
    return { x: b.x, y: b.y, w: b.width, h: b.height };
  });
  const shot = (await page.screenshot({ omitBackground: true })).toString("base64");
  const at = points.map(([cx, cy]) => [Math.round(r.x + (cx * r.w) / SIDE), Math.round(r.y + (cy * r.h) / SIDE)]);
  const raw = await page.evaluate(async ([data, at]) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = img.width;
    c.height = img.height;
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    return at.map(([x, y]) => [...g.getImageData(x, y, 1, 1).data]);
  }, [shot, at]);
  return raw.map(([red, green, , alpha]) => (alpha < 30 ? "none" : red > 200 && green < 60 ? "red" : green > 150 ? "green" : `${red},${green},${alpha}`));
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });
  const seen = {};
  try {
    // Points: on the shirt's left half, on its right half, and off the shirt.
    for (const [name, clip, turn, points, want] of [
      ["clipped", true, 0, [[35, 50], [65, 50], [10, 10]], ["red", "none", "none"]],
      // Turned a quarter clockwise, the shirt's left half is on top.
      ["clipped and turned", true, 90, [[50, 35], [50, 65], [10, 10]], ["red", "none", "none"]],
      ["whole", false, 0, [[35, 50], [65, 50], [10, 10]], ["red", "red", "red"]],
      // Clipped to a part that is not its parent, and to its parent inside out: the red shows
      // everywhere but on the shirt's painted half, where the green shirt under it shows.
      ["clipped to another part", { parent: null, clip_to: ["shirt"] }, 0, [[35, 50], [65, 50], [10, 10]], ["red", "none", "none"]],
      ["inside out", { clip: true, clip_invert: true }, 0, [[35, 50], [65, 50], [10, 10]], ["green", "red", "red"]],
      ["inside out and turned", { clip: true, clip_invert: true }, 90, [[50, 35], [50, 65], [10, 10]], ["green", "red", "red"]],
    ]) {
      const { id } = await api("POST", "/api/avatars", avatar(name, clip, turn), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: name, avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await page.waitForTimeout(600);
      seen[name] = await colours(page, points);
      assert.deepStrictEqual(seen[name], want, name);
    }
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`clipped parts in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
