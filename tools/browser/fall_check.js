// Checks a thrown thing under gravity in a real Chromium: a hit that bounces off springs up and
// back towards the thrower, falls to the bottom edge of the overlay, bounces there and fades; a
// miss that falls only drops, on the way it flew, to the same edge.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar, two effects and one
// person (Fluxer ID 990037) and takes the person off the list again at the end. Usage:
//   node tools/browser/fall_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/fall_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990037";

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
    format: "fluxtuber-avatar", format_version: 1, name: "Block",
    canvas: { width: 100, height: 100 },
    avatar: { kind: "rig", parts: [{ id: "body", image: "images/body.png", x: 50, y: 50, pivot_x: 40, pivot_y: 40, z: 0 }] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(80, 80, () => [240, 160, 60, 255]) },
  ]);
}

// Thrown from the left, so a bounce off goes back left and a miss drifts on to the right.
function throwEffect(chance) {
  const fx = {
    format: "fluxtuber-effect", format_version: 1, id: `ball-${chance}`, name: { uk: "М'ячик", en: "Ball" },
    author: "Check", icon: "builtin:tomato", caption: false, stacking: { mode: "queue", max_waiting: 3 }, params: [],
    layers: [{
      kind: "throw", image: "builtin:tomato", size: { of: "height", value: 0.1, min_px: 8 }, count: 1, every_ms: 0,
      from: { kind: "beside", side: "left", distance: 0.8, height: 0 }, aim: { x: 0.5, y: 0.5, spread: 0 },
      flight_ms: 1000, arc: 0, spin_deg: 0, easing: "linear", hit_chance: chance,
      projectile_on_hit: { kind: "bounce_off" }, projectile_on_miss: { kind: "fall" },
    }],
  };
  return ftZipStored([{ name: "effect.json", bytes: new TextEncoder().encode(JSON.stringify(fx)) }]);
}

// The thrown picture's centre and opacity, every 25 ms, until it is gone.
async function track(page) {
  const seen = [];
  for (let t = 0; t < 4000; t += 25) {
    const now = await page.evaluate(() => {
      const piece = document.querySelector(".fx > div");
      if (!piece) return null;
      const r = piece.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2, bottom: r.bottom, size: r.height, opacity: Number(getComputedStyle(piece).opacity) };
    });
    if (now) seen.push(now);
    else if (seen.length) break;
    await page.waitForTimeout(25);
  }
  return seen;
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 720 } })).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    const hit = await api("POST", "/api/effects/import", throwEffect(100), "application/x-fluxtuber-effect");
    const miss = await api("POST", "/api/effects/import", throwEffect(0), "application/x-fluxtuber-effect");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Block", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(400);
    const height = await page.evaluate(() => innerHeight);

    await api("POST", "/api/effects", { effect: hit.id, fluxer_user_id: PERSON });
    let path = await track(page);
    assert.ok(path.length > 20, `the thrown thing was seen (${path.length} times)`);
    // The impact: where it stopped moving right.
    let turn = path.findIndex((p, i) => i > 0 && p.x < path[i - 1].x - 0.5);
    assert.ok(turn > 0, "it turns back after the hit");
    const impact = path[turn - 1];
    const after = path.slice(turn);
    // It rises a third of the avatar's height, and the ball is a tenth of it.
    const top = Math.min(...after.map((p) => p.y));
    assert.ok(impact.y - top > 2.5 * impact.size, `it springs up after the hit (${impact.y} to ${top}, ball ${impact.size})`);
    assert.ok(after.at(-1).x < impact.x - 20, "and goes back towards the thrower");
    const lowest = Math.max(...after.map((p) => p.bottom));
    assert.ok(Math.abs(lowest - height) < 12, `it reaches the bottom edge (${lowest} of ${height})`);
    const low = after.findIndex((p) => p.bottom > lowest - 3);
    assert.ok(after.slice(low).some((p) => p.bottom < lowest - 10), "and bounces on it");
    assert.ok(after.at(-1).opacity < 0.5, "it fades at the end");

    await api("POST", "/api/effects", { effect: miss.id, fluxer_user_id: PERSON });
    path = await track(page);
    const fallsAt = path.findIndex((p, i) => i > 0 && p.y > path[i - 1].y + 1);
    assert.ok(fallsAt > 0, "a miss starts to fall");
    const drop = path.slice(fallsAt - 1);
    assert.ok(drop.every((p) => p.y >= drop[0].y - 1), "a miss never goes up from where it missed");
    assert.ok(drop.at(-1).x >= drop[0].x, "it drifts on the way it flew");
    const bottom = Math.max(...drop.map((p) => p.bottom));
    assert.ok(Math.abs(bottom - height) < 12, `a miss reaches the bottom edge (${bottom} of ${height})`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("things falling under gravity in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
