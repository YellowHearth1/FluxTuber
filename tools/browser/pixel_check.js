// Checks `effects.pixel_art` in a real Chromium: a tiny picture, half red and half blue, is
// drawn many times bigger. With pixel art the edge between the halves stays sharp; without
// it the browser smooths the edge into purple. Not part of check.sh, for the same reason as
// pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990005) and takes the person off the list again at the end. Usage:
//   node tools/browser/pixel_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/pixel_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990005";
const SIDE = 8;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// One part filling the canvas: red on the left half, blue on the right.
function avatar(name, pixelArt) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: {
      kind: "rig",
      parts: [{ id: "body", name: "body", image: "images/body.png", x: SIDE / 2, y: SIDE / 2,
        pivot_x: SIDE / 2, pivot_y: SIDE / 2 }],
    },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null, pixel_art: pixelArt },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(SIDE, SIDE, (x) => (x < SIDE / 2 ? [255, 0, 0, 255] : [0, 0, 255, 255])) },
  ]);
}

// How many pixels along the middle row of the avatar are neither red nor blue.
async function mixedPixels(page) {
  const box = await page.$eval("#stage .avatar", (a) => {
    const r = a.getBoundingClientRect();
    return { x: Math.round(r.x) + 2, y: Math.round(r.y + r.height / 2), width: Math.round(r.width) - 4, height: 1 };
  });
  const shot = (await page.screenshot({ clip: box, omitBackground: true })).toString("base64");
  return page.evaluate(async ([data, width]) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = width;
    c.height = 1;
    c.getContext("2d").drawImage(img, 0, 0);
    const px = c.getContext("2d").getImageData(0, 0, width, 1).data;
    let mixed = 0;
    for (let i = 0; i < px.length; i += 4) {
      const [r, , b] = [px[i], px[i + 1], px[i + 2]];
      if (!((r > 245 && b < 10) || (b > 245 && r < 10))) mixed += 1;
    }
    return { mixed, width };
  }, [shot, box.width]);
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  const seen = {};
  try {
    for (const pixelArt of [true, false]) {
      const { id } = await api("POST", "/api/avatars", avatar(`Pixels ${pixelArt}`, pixelArt), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Pixels", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await page.waitForTimeout(600);
      seen[pixelArt ? "pixel_art" : "smooth"] = await mixedPixels(page);
    }
    assert.ok(seen.pixel_art.width > SIDE * 10, `the avatar is drawn big: ${seen.pixel_art.width}`);
    assert.ok(seen.pixel_art.mixed <= 2, `pixel art keeps a sharp edge: ${seen.pixel_art.mixed} mixed`);
    assert.ok(seen.smooth.mixed >= 10, `without it the edge is smoothed: ${seen.smooth.mixed} mixed`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`pixel art in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
