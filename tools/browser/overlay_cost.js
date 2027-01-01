// How much of the overlay's main thread each kind of part movement costs, in a real Chromium
// (PLAN-PNGTUBER.md stage C, "overlay CPU per feature"). For each feature three people wear an
// avatar of a 512 × 512 body with one part that uses it, and the overlay is watched for a few
// seconds, talking on and off where the feature needs talk. It prints one line per feature with
// the main thread's busy share. Not part of check.sh, for the same reason as pages_check.js:
// the numbers depend on the machine, so it reports them and fails only on page errors.
//
// Needs a running FluxTuber with an empty data folder: it adds avatars and three people
// (Fluxer IDs 990051 to 990053) and takes the people off the list again at the end. Usage:
//   node tools/browser/overlay_cost.js <server address> [Chromium DevTools address] [feature]
// With a feature name (or the start of one), only that feature is measured.
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools, only] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/overlay_cost.js <server address> [DevTools address]");
  process.exit(2);
}
const PEOPLE = ["990051", "990052", "990053"];
const SIDE = 512;
const WATCH_MS = 4000;

// The part that carries each feature, on top of the body. `talks` toggles talking while
// watching, for features that move with speech.
const FEATURES = [
  { name: "still", part: {} },
  { name: "talking (jump)", part: {}, talks: true, effects: { bounce_on_talk: { height_px: 12, duration_ms: 250 } } },
  { name: "wobble", part: { wobble: { x_amp: 6, x_freq: 0.5, y_amp: 3, y_freq: 0.7 } } },
  { name: "spin", part: { spin: { deg_per_s: 90 } } },
  { name: "breathe", part: { breathe: { amount: 0.05, period_ms: 3000 } } },
  { name: "drag (talking)", part: { drag: { follow_ms: 150, stretch: 1, spring: 0.5 } }, talks: true, effects: { bounce_on_talk: { height_px: 12, duration_ms: 250 } } },
  { name: "bend (wag)", part: { bend: { segments: 6, stiffness: 20, damping: 0.5, wag: { deg: 20, period_ms: 1000 } } }, tall: true },
  { name: "twist", part: { twist: { deg: 15, period_ms: 1500, x: 0.5, y: 1 } }, tall: true },
  { name: "sheet (8 fps)", part: { sheet: { columns: 4, fps: 8 } }, sheet: true },
  { name: "rainbow", part: { rainbow_ms: 3000 } },
  { name: "clip", part: { clip: true } },
  { name: "outline (talking)", part: {}, talks: true, effects: { bounce_on_talk: { height_px: 12, duration_ms: 250 }, outline: { color: "#ffffff", width_px: 4 } } },
  { name: "shadow (talking)", part: {}, talks: true, effects: { bounce_on_talk: { height_px: 12, duration_ms: 250 }, shadow: { color: "#000000", x_px: 0, y_px: 8, blur_px: 12, opacity: 0.5 } } },
  { name: "aura (silent)", part: {}, talks: false, effects: { aura: { color: "#ffcc00", size_px: 16, flicker: 0.7 } } },
  { name: "screen (silent)", part: {}, talks: false, effects: { screen: { background: "#101418", lines: 0.4, split_px: 2, roll: 0.3 } } },
  { name: "light (talking)", part: {}, talks: true, effects: { bounce_on_talk: { height_px: 12, duration_ms: 250 }, light: { x: 0, y: 0, radius_px: 600, color: "#ffffff", energy: 1 } } },
];

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A grey body filling the canvas and one coloured part in the middle, as the feature says.
function avatar(feature) {
  const w = feature.sheet ? 128 * 4 : feature.tall ? 48 : 128;
  const h = feature.tall ? 240 : 128;
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: `Cost ${feature.name}`,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [
      { id: "body", name: "body", image: "images/body.png", x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2 },
      {
        id: "thing", name: "thing", parent: "body", image: "images/thing.png", z: 1,
        x: 0, y: feature.tall ? 0 : -60, pivot_x: (feature.sheet ? 128 : w) / 2, pivot_y: feature.tall ? 0 : h / 2,
        ...feature.part,
      },
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null, ...(feature.effects || {}) },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(SIDE, SIDE, () => [128, 128, 128, 255]) },
    { name: "images/thing.png", bytes: paintedPng(w, h, (x) => [200, 60 + ((x * 3) % 190), 60, 255]) },
  ]);
}

async function busy(cdp) {
  const { metrics } = await cdp.send("Performance.getMetrics");
  return (metrics.find((m) => m.name === "TaskDuration") || {}).value || 0;
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  await page.setViewportSize({ width: 1920, height: 1080 });
  const cdp = await context.newCDPSession(page);
  await cdp.send("Performance.enable");
  const rows = [];
  try {
    for (const feature of FEATURES.filter((f) => !only || f.name.startsWith(only))) {
      const { id } = await api("POST", "/api/avatars", avatar(feature), "application/x-fluxtuber");
      for (const [i, person] of PEOPLE.entries()) {
        await api("PUT", `/api/participants/${person}`, { display_name: `Cost ${i + 1}`, avatar: id, visible: true });
      }
      await page.goto(`${server}/overlay?only=${PEOPLE.join(",")}&sound=0`);
      await page.waitForFunction(() => document.querySelectorAll("#stage .avatar").length === 3);
      await page.waitForTimeout(1500);
      const before = await busy(cdp);
      const start = Date.now();
      let talking = false;
      while (Date.now() - start < WATCH_MS) {
        if (feature.talks) {
          talking = !talking;
          for (const person of PEOPLE) await api("POST", "/api/speaking", { fluxer_user_id: person, speaking: talking });
        }
        await page.waitForTimeout(400);
      }
      const share = (await busy(cdp)) - before;
      const pct = (share / ((Date.now() - start) / 1000)) * 100;
      for (const person of PEOPLE) await api("POST", "/api/speaking", { fluxer_user_id: person, speaking: false });
      rows.push({ feature: feature.name, main_thread_pct: +pct.toFixed(2) });
    }
    for (const row of rows) console.log(`${row.feature.padEnd(16)} ${row.main_thread_pct.toFixed(2)} %`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
  } finally {
    for (const person of PEOPLE) await api("DELETE", `/api/participants/${person}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
