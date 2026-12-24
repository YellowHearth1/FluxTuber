// Checks parts that are knocked back by a hit (docs/FORMAT.md, part `hit`) in a real Chromium:
// a thrown thing that hits pushes the hat sideways and turns it, the feather hanging from the
// hat moves with it, the body stays put, and everything is back in place afterwards. A throw
// that misses moves nothing.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar, the example effect and
// one person (Fluxer ID 990035) and takes the person off the list again at the end. Usage:
//   node tools/browser/hit_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/hit_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990036";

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
      { id: "hat", image: "images/hat.png", x: 50, y: 30, pivot_x: 15, pivot_y: 20, z: 1,
        hit: { push_px: 15, turn_deg: 20, duration_ms: 600 } },
      { id: "feather", parent: "hat", image: "images/feather.png", x: 10, y: -10, pivot_x: 3, pivot_y: 10, z: 2 },
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(60, 60, () => [240, 160, 60, 255]) },
    { name: "images/hat.png", bytes: paintedPng(30, 20, () => [40, 40, 200, 255]) },
    { name: "images/feather.png", bytes: paintedPng(6, 10, () => [40, 200, 40, 255]) },
  ]);
}

// A throw with nothing of its own on a hit, so only the avatar's own parts react.
function throwEffect(chance) {
  const fx = {
    format: "fluxtuber-effect", format_version: 1, id: `pebble-${chance}`, name: { uk: "Камінець", en: "Pebble" },
    author: "Check", icon: "builtin:tomato", caption: false, stacking: { mode: "queue", max_waiting: 3 }, params: [],
    layers: [{
      kind: "throw", image: "builtin:tomato", size: { of: "height", value: 0.1, min_px: 8 }, count: 1, every_ms: 0,
      from: { kind: "beside", side: "left", distance: 0.8, height: -0.2 }, aim: { x: 0.5, y: 0.3, spread: 0 },
      flight_ms: 200, arc: 0, spin_deg: 0, easing: "linear", hit_chance: chance,
      projectile_on_hit: { kind: "squash", ms: 80 }, projectile_on_miss: { kind: "fly_past" },
    }],
  };
  return ftZipStored([{ name: "effect.json", bytes: new TextEncoder().encode(JSON.stringify(fx)) }]);
}

// Where each picture is drawn now, by the file it shows, in page pixels.
const boxes = (page) => page.$$eval("#stage .avatar .canvas img", (imgs) => Object.fromEntries(imgs.map((i) => {
  const r = i.getBoundingClientRect();
  const name = decodeURIComponent(i.src).match(/(body|hat|feather)\.png/)[1];
  return [name, { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) }];
})));

// How far each picture got from where it was, at most, while `ms` pass.
async function furthest(page, before, ms) {
  const most = { body: 0, hat: 0, feather: 0, hatWider: 0 };
  for (let t = 0; t < ms; t += 30) {
    await page.waitForTimeout(30);
    const now = await boxes(page);
    for (const k of ["body", "hat", "feather"]) most[k] = Math.max(most[k], now[k].x - before[k].x);
    most.hatWider = Math.max(most.hatWider, now.hat.w - before.hat.w);
  }
  return most;
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    const hit = await api("POST", "/api/effects/import", throwEffect(100), "application/x-fluxtuber-effect");
    const miss = await api("POST", "/api/effects/import", throwEffect(0), "application/x-fluxtuber-effect");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Hat", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(400);
    const before = await boxes(page);
    // Thrown from the left, so the hat goes right, away from the thrower.
    await api("POST", "/api/effects", { effect: hit.id, fluxer_user_id: PERSON });
    const most = await furthest(page, before, 900);
    assert.ok(most.hat >= 5, `the hat is pushed right (${JSON.stringify(most)})`);
    assert.ok(most.hatWider >= 2, `the hat turns (${JSON.stringify(most)})`);
    assert.ok(most.feather >= 5, `the feather moves with the hat (${JSON.stringify(most)})`);
    assert.strictEqual(most.body, 0, "the body stays where it is");
    await page.waitForTimeout(600);
    assert.deepStrictEqual(await boxes(page), before, "everything is back in place");
    await api("POST", "/api/effects", { effect: miss.id, fluxer_user_id: PERSON });
    const still = await furthest(page, before, 900);
    assert.deepStrictEqual([still.hat, still.feather, still.body], [0, 0, 0], "a miss moves nothing");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("parts knocked back by a hit in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
