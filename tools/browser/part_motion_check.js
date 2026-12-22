// Checks an effect that moves one rig part (docs/effects/SPEC.md, `motion` with `part`) in a
// real Chromium: the example "hat-wiggle" turns and lifts only the part named "hat", about its
// pivot, while the rest of the avatar stays put, and the hat is back where it was afterwards.
// A second effect fades only the hat out and in again.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar, the example effect and
// one person (Fluxer ID 990035) and takes the person off the list again at the end. Usage:
//   node tools/browser/part_motion_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/part_motion_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990035";
const root = path.join(__dirname, "..", "..");

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

function avatar() {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Hat",
    canvas: { width: 100, height: 100 },
    avatar: { kind: "rig", parts: [
      { id: "body", image: "images/body.png", x: 50, y: 60, pivot_x: 30, pivot_y: 30, z: 0 },
      { id: "p2", name: "hat", image: "images/hat.png", x: 50, y: 30, pivot_x: 15, pivot_y: 20, z: 1 },
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(60, 60, () => [240, 160, 60, 255]) },
    { name: "images/hat.png", bytes: paintedPng(30, 20, () => [40, 40, 200, 255]) },
  ]);
}

function effect() {
  const text = fs.readFileSync(path.join(root, "docs/effects/examples/hat-wiggle.json"));
  return ftZipStored([{ name: "effect.json", bytes: new Uint8Array(text) }]);
}

// A motion that only fades the hat out and in again.
function fadeEffect() {
  const fx = {
    format: "fluxtuber-effect", format_version: 1, id: "hat-fade", name: { uk: "Сховати капелюх", en: "Fade the hat" },
    author: "Check", icon: "builtin:star", caption: false, stacking: { mode: "queue", max_waiting: 3 }, params: [],
    layers: [{ kind: "motion", part: "hat", duration_ms: 600, keyframes: [{ opacity: 1 }, { opacity: 0 }, { opacity: 1 }] }],
  };
  return ftZipStored([{ name: "effect.json", bytes: new TextEncoder().encode(JSON.stringify(fx)) }]);
}

// Each picture's opacity now, by the file it shows.
const opacities = (page) => page.$$eval("#stage .avatar .canvas img", (imgs) => Object.fromEntries(imgs.map((i) => {
  const name = decodeURIComponent(i.src).match(/(body|hat)\.png/)[1];
  return [name, Math.round(Number(getComputedStyle(i).opacity) * 1000) / 1000];
})));

// Where each picture is drawn now, by the file it shows, in page pixels.
const boxes = (page) => page.$$eval("#stage .avatar .canvas img", (imgs) => Object.fromEntries(imgs.map((i) => {
  const r = i.getBoundingClientRect();
  const name = decodeURIComponent(i.src).match(/(body|hat)\.png/)[1];
  return [name, { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) }];
})));

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    const fx = await api("POST", "/api/effects/import", effect(), "application/x-fluxtuber-effect");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Hat", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(400);
    const before = await boxes(page);
    await api("POST", "/api/effects", { effect: fx.id, fluxer_user_id: PERSON });
    let moved = false;
    let bodyMoved = false;
    for (let i = 0; i < 20; i++) {
      await page.waitForTimeout(40);
      const now = await boxes(page);
      moved ||= JSON.stringify(now.hat) !== JSON.stringify(before.hat);
      bodyMoved ||= JSON.stringify(now.body) !== JSON.stringify(before.body);
    }
    assert.ok(moved, "the hat moves");
    assert.ok(!bodyMoved, "the body stays where it is");
    await page.waitForTimeout(1200);
    assert.deepStrictEqual(await boxes(page), before, "the hat is back in its place");
    // A fade on the same part: the hat goes almost clear and comes back, the body stays solid.
    const fade = await api("POST", "/api/effects/import", fadeEffect(), "application/x-fluxtuber-effect");
    await api("POST", "/api/effects", { effect: fade.id, fluxer_user_id: PERSON });
    let low = { hat: 1, body: 1 };
    for (let i = 0; i < 25; i++) {
      await page.waitForTimeout(30);
      const now = await opacities(page);
      low = { hat: Math.min(low.hat, now.hat), body: Math.min(low.body, now.body) };
    }
    assert.ok(low.hat < 0.2, `the hat fades (lowest ${low.hat})`);
    assert.strictEqual(low.body, 1, "the body does not fade");
    await page.waitForTimeout(800);
    assert.deepStrictEqual(await opacities(page), { body: 1, hat: 1 }, "the hat is solid again");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("one part moved by an effect in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
