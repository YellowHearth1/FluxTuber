// Checks the old screen (docs/FORMAT.md, `effects.screen`) in a real Chromium: the whole canvas
// turns into a dark screen, lines cross the avatar, and its red and green stand apart at its
// edges; with no background, the same on the avatar's own shape only.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one avatar and one person
// (Fluxer ID 990045) and takes the person off the list again at the end. Usage:
//   node tools/browser/screen_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/screen_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990045";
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

// A grey 60 × 60 square in the middle, on a black screen with dark lines and colours 6 pixels
// apart, and no rolling band, so every read is the same.
function avatar(background = "#000000") {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Screen",
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [{ id: "body", image: "images/grey.png", x: 100, y: 100, pivot_x: 30, pivot_y: 30, z: 0 }] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null, screen: { background, lines: 0.6, split_px: 6, roll: 0 } },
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
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Screen", avatar: made.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(600);
    // A corner of the canvas, far from the square: the screen itself, black and solid.
    const [corner] = await colours(page, [[8, 8]]);
    assert.ok(corner[0] < 20 && corner[1] < 20 && corner[3] > 250, `a solid dark screen: ${corner}`);
    // Down the middle of the square, every half pixel of the canvas: the lines make it darker
    // and lighter in turn.
    const column = [];
    for (let y = 80; y <= 120; y += 0.5) column.push([100, y]);
    const greys = (await colours(page, column)).map((c) => c[2]);
    assert.ok(Math.max(...greys) - Math.min(...greys) > 40, `lines across the square: ${greys}`);
    // Just past the square's right edge only red is left, just before its left edge only green.
    const [right, left] = await colours(page, [[133, 100], [67, 100]]);
    assert.ok(right[0] > 60 && right[1] < 20, `red stands out on the right: ${right}`);
    assert.ok(left[1] > 60 && left[0] < 20, `green stands out on the left: ${left}`);
    // With no background the screen is drawn on the avatar's own shape: the canvas round it
    // stays see-through, and the lines and the colours apart are on the square only.
    const bare = await api("POST", "/api/avatars", avatar(null), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Screen", avatar: bare.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(600);
    const [clear] = await colours(page, [[8, 8]]);
    assert.ok(clear[3] < 10, `no screen round the shape: ${clear}`);
    const shaped = (await colours(page, column)).map((c) => c[2]);
    assert.ok(Math.max(...shaped) - Math.min(...shaped) > 40, `lines across the shape: ${shaped}`);
    const [bareRight] = await colours(page, [[133, 100]]);
    assert.ok(bareRight[0] > 60 && bareRight[1] < 20, `red stands out on the right: ${bareRight}`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("the old screen in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
