// Checks parts that bend (docs/FORMAT.md, part `bend`) in a real Chromium: a tail at rest is
// drawn on its canvas just as its picture would be, a wagging tail swings to both sides and
// keeps moving, its own picture stays hidden, and an expression that hides the tail hides the
// canvas too.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds two avatars and one person
// (Fluxer ID 990038) and takes the person off the list again at the end. Usage:
//   node tools/browser/bend_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/bend_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990038";

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A body with a tail hanging from its middle: the tail is 10 pixels wide and 80 long, pivot on
// its top edge.
function avatar(bend, name) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: 200, height: 200 },
    avatar: { kind: "rig", parts: [
      { id: "body", image: "images/body.png", x: 100, y: 60, pivot_x: 30, pivot_y: 30, z: 0 },
      { id: "tail", image: "images/tail.png", x: 100, y: 90, pivot_x: 5, pivot_y: 0, z: 1, bend },
    ] },
    expressions: [{ name: "tailless", hide: ["tail"] }],
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(60, 60, () => [240, 160, 60, 255]) },
    { name: "images/tail.png", bytes: paintedPng(10, 80, () => [40, 40, 200, 255]) },
  ]);
}

// Where the tail's drawn pixels are on its canvas, in the part's own picture pixels: the
// leftmost and rightmost column with paint in the bottom fifth, and how many pixels are painted.
const tip = (page) => page.$eval("#stage canvas.bend", (c) => {
  const ctx = c.getContext("2d");
  const { data } = ctx.getImageData(0, 0, c.width, c.height);
  const zoom = c.width / parseFloat(c.style.width);
  let left = Infinity, right = -Infinity, painted = 0, lowest = 0;
  for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) {
    if (data[(y * c.width + x) * 4 + 3] > 128) { painted++; lowest = Math.max(lowest, y); }
  }
  for (let y = Math.floor(lowest * 0.9); y <= lowest; y++) for (let x = 0; x < c.width; x++) {
    if (data[(y * c.width + x) * 4 + 3] > 128) { left = Math.min(left, x); right = Math.max(right, x); }
  }
  return { left: left / zoom, right: right / zoom, painted: painted / zoom / zoom, display: c.style.display };
});

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const calm = await api("POST", "/api/avatars", avatar({ segments: 4 }, "Calm"), "application/x-fluxtuber");
    const wagging = await api("POST", "/api/avatars", avatar({ segments: 6, wag: { deg: 30, period_ms: 600 } }, "Wag"), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Tail", avatar: calm.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage canvas.bend");
    await page.waitForTimeout(600);
    const hidden = await page.$eval("#stage .avatar img[src*='tail']", (i) => getComputedStyle(i).visibility);
    assert.strictEqual(hidden, "hidden", "the tail's own picture is hidden");
    const rest = await tip(page);
    // The canvas has room to swing round the pivot; at rest the tail is 10 wide and 80 long.
    assert.ok(Math.abs(rest.right - rest.left - 10) <= 2, `straight at rest: ${JSON.stringify(rest)}`);
    assert.ok(Math.abs(rest.painted - 800) <= 60, `the whole picture is drawn: ${JSON.stringify(rest)}`);

    // An expression that hides the tail hides its canvas.
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: "tailless" });
    await page.waitForTimeout(300);
    assert.strictEqual((await tip(page)).display, "none", "hidden with its picture");
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: null });

    // The wagging tail swings both ways around where it hangs at rest.
    await api("PUT", `/api/people/${PERSON}/avatar`, { avatar: wagging.id });
    await page.waitForSelector("#stage canvas.bend");
    await page.waitForTimeout(400);
    let low = Infinity, high = -Infinity;
    for (let i = 0; i < 20; i++) {
      await page.waitForTimeout(50);
      const now = await tip(page);
      low = Math.min(low, now.left);
      high = Math.max(high, now.right);
    }
    assert.ok(low < rest.left - 10 && high > rest.right + 10, `it wags both ways: ${low} to ${high} (rest ${rest.left} to ${rest.right})`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("bending parts in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
