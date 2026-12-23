// Checks rainbow parts (docs/FORMAT.md, `rainbow_ms`) in a real Chromium: a white square that
// goes round the rainbow once a second shows many different colours within a round, and a tinted
// square with no rainbow keeps its one colour. Not part of check.sh, for the same reason as
// pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990037) and takes the person off the list again at the end. Usage:
//   node tools/browser/rainbow_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/rainbow_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990037";
const SIDE = 40;

// An avatar of one white square with the given extra part settings.
function avatar(name, extra) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [{
      id: "body", name: "body", image: "images/white.png",
      x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, ...extra,
    }] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/white.png", bytes: paintedPng(SIDE, SIDE, () => [255, 255, 255, 255]) },
  ]);
}

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// The colour in the middle of the avatar, read from a screenshot so the browser's own
// compositing is what is checked.
async function middle(page) {
  const box = await page.$eval("#stage .avatar", (a) => {
    const r = a.getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 2) - 1, y: Math.round(r.y + r.height / 2) - 1, width: 2, height: 2 };
  });
  const shot = (await page.screenshot({ clip: box, omitBackground: true })).toString("base64");
  return page.evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = c.height = 2;
    c.getContext("2d").drawImage(img, 0, 0);
    return [...c.getContext("2d").getImageData(1, 1, 1, 1).data];
  }, shot);
}

const near = (got, want) => got.every((v, i) => Math.abs(v - want[i]) <= 4);

// The nearest of six colours round the rainbow, by hue.
function hue([r, g, b]) {
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  if (max - min < 30) return "grey";
  let h;
  if (max === r) h = ((g - b) / (max - min) + 6) % 6;
  else if (max === g) h = (b - r) / (max - min) + 2;
  else h = (r - g) / (max - min) + 4;
  return ["red", "yellow", "green", "cyan", "blue", "magenta"][Math.round(h) % 6];
}

async function show(page, extra, label) {
  const { id } = await api("POST", "/api/avatars", avatar(label, extra), "application/x-fluxtuber");
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Rainbow", avatar: id, visible: true });
  await page.goto(`${server}/overlay?only=${PERSON}`);
  await page.waitForFunction(() => {
    const img = document.querySelector("#stage .avatar img");
    return img && img.complete && img.naturalWidth > 0;
  });
}

async function hues(page, count, gap) {
  const seen = new Set();
  for (let i = 0; i < count; i++) {
    seen.add(hue(await middle(page)));
    await page.waitForTimeout(gap);
  }
  return [...seen].sort();
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  const seen = {};
  try {
    await show(page, { rainbow_ms: 1000 }, "Rainbow");
    seen.rainbow = await hues(page, 16, 70);
    assert.ok(seen.rainbow.length >= 4 && !seen.rainbow.includes("grey"), `many colours: ${seen.rainbow}`);

    await show(page, { tint: "#00ff00" }, "Tinted");
    seen.tinted = await hues(page, 6, 120);
    assert.deepStrictEqual(seen.tinted, ["green"], "a tint without a rainbow keeps its colour");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`rainbow parts in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
