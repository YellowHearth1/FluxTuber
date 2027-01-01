// Checks the aura round the avatar (docs/FORMAT.md, `effects.aura`) in a real Chromium: a glow
// in the aura's colour lies round the avatar's shape and fades with distance, it flickers over
// time, and the avatar itself stays as it is.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one avatar and one person
// (Fluxer ID 990044) and takes the person off the list again at the end. Usage:
//   node tools/browser/aura_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/aura_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990044";
const SIDE = 200;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A grey 60 × 60 square in the middle with a red aura reaching 20 pixels that flickers fully.
function avatar() {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Aura",
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [{ id: "body", image: "images/grey.png", x: 100, y: 100, pivot_x: 30, pivot_y: 30, z: 0 }] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null, aura: { color: "#ff0000", size_px: 20, flicker: 1 } },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/grey.png", bytes: paintedPng(60, 60, () => [160, 160, 160, 255]) },
  ]);
}

// The colours at points of the avatar's canvas, from one screenshot.
async function colours(page, points) {
  const r = await page.$eval("#stage .avatar .canvas", (c) => {
    const b = c.getBoundingClientRect();
    return { x: b.x, y: b.y, w: b.width, h: b.height };
  });
  const shot = (await page.screenshot({ omitBackground: true })).toString("base64");
  const at = points.map(([cx, cy]) => [Math.round(r.x + (cx * r.w) / SIDE), Math.round(r.y + (cy * r.h) / SIDE)]);
  return page.evaluate(async ([data, at]) => {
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
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const made = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Aura", avatar: made.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(600);
    // Inside the square, just outside its right edge, further out, and far beyond the glow;
    // read eight times over three seconds.
    const points = [[100, 100], [134, 100], [145, 100], [195, 100]];
    const reads = [];
    for (let i = 0; i < 8; i += 1) {
      reads.push(await colours(page, points));
      await page.waitForTimeout(380);
    }
    for (const [inside, near, further, far] of reads) {
      assert.ok(Math.abs(inside[0] - 160) < 6 && inside[3] > 250, `the grey square as drawn: ${inside}`);
      assert.ok(near[0] > 200 && near[1] < 40 && near[3] > 20, `a red glow just outside: ${near}`);
      assert.ok(further[3] <= near[3], `the glow fades outwards: ${near} then ${further}`);
      assert.ok(far[3] < 8, `nothing far beyond: ${far}`);
    }
    const nears = reads.map((r) => r[1][3]);
    assert.ok(Math.max(...nears) - Math.min(...nears) > 15, `the glow flickers: ${nears}`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("the aura in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
