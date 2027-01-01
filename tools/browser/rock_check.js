// Checks parts that rock (docs/FORMAT.md, part `rock`) in a real Chromium: a rocking part turns
// both ways about its pivot, no further than its `deg`, its child rocks with it, and a part
// beside it stays still.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar and one person (Fluxer
// ID 990041) and takes the person off the list again at the end. Usage:
//   node tools/browser/rock_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/rock_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990041";
const DEG = 20;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// An earring hanging from a point above its picture, a bead on it, and a body that stays.
function avatar() {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Earring",
    canvas: { width: 200, height: 200 },
    avatar: { kind: "rig", parts: [
      { id: "body", image: "images/body.png", x: 100, y: 120, pivot_x: 40, pivot_y: 40, z: 0 },
      { id: "ring", image: "images/ring.png", x: 100, y: 40, pivot_x: 5, pivot_y: -20, z: 1,
        rock: { deg: DEG, period_ms: 1000 } },
      { id: "bead", parent: "ring", image: "images/bead.png", x: 0, y: 30, pivot_x: 4, pivot_y: 4, z: 2 },
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(80, 80, () => [240, 160, 60, 255]) },
    { name: "images/ring.png", bytes: paintedPng(10, 30, () => [200, 200, 40, 255]) },
    { name: "images/bead.png", bytes: paintedPng(8, 8, () => [200, 40, 40, 255]) },
  ]);
}

// How far each picture is turned now, in degrees, by the file it shows.
const angles = (page) => page.$$eval("#stage .avatar .canvas img", (imgs) => Object.fromEntries(imgs.map((i) => {
  const name = decodeURIComponent(i.src).match(/(body|ring|bead)\.png/)[1];
  const turn = /rotate\((-?[\d.e-]+)deg\)/.exec(i.style.transform);
  return [name, turn ? Number(turn[1]) : 0];
})));

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Earring", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(300);
    let [low, high] = [0, 0];
    for (let i = 0; i < 30; i++) {
      await page.waitForTimeout(40);
      const now = await angles(page);
      assert.strictEqual(now.body, 0, "the body does not turn");
      assert.ok(Math.abs(now.bead - now.ring) < 1e-6, `the bead turns with the ring: ${JSON.stringify(now)}`);
      low = Math.min(low, now.ring);
      high = Math.max(high, now.ring);
    }
    assert.ok(high > DEG * 0.8 && high <= DEG + 1e-6, `rocks one way, up to ${DEG}°: ${high}`);
    assert.ok(low < -DEG * 0.8 && low >= -DEG - 1e-6, `and the other way: ${low}`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("parts that rock in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
