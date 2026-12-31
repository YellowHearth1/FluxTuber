// Checks parts whose picture leans (docs/FORMAT.md, part `twist`) in a real Chromium: the
// picture is drawn on its own canvas and hidden, its bottom row stays put while its top row
// swings to both sides, and an expression that hides the part hides the canvas too.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one avatar and one person
// (Fluxer ID 990039) and takes the person off the list again at the end. Usage:
//   node tools/browser/shade_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/shade_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990039";

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A 20 × 100 stalk standing on its bottom edge, leaning round the middle of that edge, on a
// 40 × 120 picture with room at the sides.
function avatar() {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Stalk",
    canvas: { width: 200, height: 200 },
    avatar: { kind: "rig", parts: [
      { id: "stalk", image: "images/stalk.png", x: 100, y: 100, pivot_x: 20, pivot_y: 60, z: 0,
        twist: { deg: 20, period_ms: 600, x: 0.5, y: 1 } },
    ] },
    expressions: [{ name: "gone", hide: ["stalk"] }],
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/stalk.png", bytes: paintedPng(40, 120, (x, y) => (x >= 10 && x < 30 && y >= 20 ? [40, 160, 60, 255] : [0, 0, 0, 0])) },
  ]);
}

// The middle of the painted columns a few rows below the top of the painted area and a few rows
// above its bottom, on the part's canvas.
const middles = (page) => page.$eval("#stage canvas.shade", (c) => {
  const { data } = c.getContext("2d").getImageData(0, 0, c.width, c.height);
  const painted = (x, y) => data[(y * c.width + x) * 4 + 3] > 128;
  const rows = [];
  for (let y = 0; y < c.height; y++) {
    let sum = 0, n = 0;
    for (let x = 0; x < c.width; x++) if (painted(x, y)) { sum += x; n++; }
    if (n) rows.push(sum / n);
  }
  return { top: rows[3], bottom: rows[rows.length - 4], display: c.style.display };
});

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const made = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Stalk", avatar: made.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage canvas.shade");
    await page.waitForTimeout(300);
    const hidden = await page.$eval("#stage .avatar img[src*='stalk']", (i) => getComputedStyle(i).visibility);
    assert.strictEqual(hidden, "hidden", "the part's own picture is hidden");
    // The canvas has the same room on every side, so its middle is where the picture's is.
    const [pic, can] = await page.$$eval("#stage .avatar img[src*='stalk'], #stage canvas.shade", (els) =>
      els.map((e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }));
    assert.ok(Math.hypot(pic[0] - can[0], pic[1] - can[1]) < 1.5, `in the picture's place: ${pic} and ${can}`);
    let low = Infinity, high = -Infinity, bottomLow = Infinity, bottomHigh = -Infinity;
    for (let i = 0; i < 24; i++) {
      await page.waitForTimeout(40);
      const { top, bottom } = await middles(page);
      low = Math.min(low, top);
      high = Math.max(high, top);
      bottomLow = Math.min(bottomLow, bottom);
      bottomHigh = Math.max(bottomHigh, bottom);
    }
    // The picture is cut to the 20 × 100 stalk on import. The turn is in shares of width and
    // height, so 20° moves the top about sin 20° × 20, 6 to 7 pixels, either way.
    assert.ok(high - low > 6, `the top swings both ways: ${low} to ${high}`);
    assert.ok(bottomHigh - bottomLow < 2, `the bottom stays: ${bottomLow} to ${bottomHigh}`);

    await api("PUT", `/api/people/${PERSON}/expression`, { expression: "gone" });
    await page.waitForTimeout(300);
    assert.strictEqual((await middles(page)).display, "none", "hidden with its picture");
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: null });
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("leaning parts in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
