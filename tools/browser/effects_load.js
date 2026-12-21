// The measurement of docs/effects/SPEC.md §7 in a real Chromium: three avatars, eight throws of
// a 1 MiB animated GIF in ten seconds (three at a time), and one 60 s colour costume. It
// reports the main thread's share during the burst and two seconds after, the JS heap, and
// whether page nodes or object URLs were left behind. Not part of check.sh, for the same reason
// as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder: it adds two effects and three people
// (Fluxer IDs 990011 to 990013) and takes the people off the list again at the end. Usage:
//   node tools/browser/effects_load.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { animatedGif } = require(path.join(__dirname, "test_gif.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/effects_load.js <server address> [DevTools address]");
  process.exit(2);
}
const PEOPLE = ["990011", "990012", "990013"];

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

function effectFile(manifest, files = []) {
  return ftZipStored([
    { name: "effect.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    ...files,
  ]);
}

// A throw of an animated GIF of about 1 MiB: 256 × 256, 40 frames.
function gifThrow() {
  const colours = [[220, 40, 40], [240, 200, 40], [40, 160, 60], [40, 90, 220]];
  const frames = Array.from({ length: 40 }, (_, i) => ({ rgb: colours[i % 4], ms: 60 }));
  const gif = animatedGif(256, 256, frames);
  const manifest = {
    format: "fluxtuber-effect", format_version: 1, id: "load-throw",
    name: { uk: "Навантаження", en: "Load" }, icon: "builtin:tomato", caption: false,
    stacking: { mode: "together", max_together: 3, max_waiting: 8 },
    params: [],
    layers: [{
      kind: "throw", image: "images/big.gif",
      size: { of: "height", value: 0.2, min_px: 24, max_px: 160 },
      count: 1, every_ms: 350,
      from: { kind: "screen_edge", edges: ["left", "right", "top"] },
      aim: { anchor: "face", spread: 0.2 },
      flight_ms: { rand: [450, 700] }, arc: { rand: [0.1, 0.5] }, spin_deg: { rand: [240, 540] },
      easing: "ease-in", hit_chance: 70,
      projectile_on_hit: { kind: "squash", ms: 90 }, projectile_on_miss: { kind: "fly_past" },
      on_hit: [{ kind: "motion", duration_ms: 520, easing: "ease-out", origin: "bottom", mirror: "flight",
        keyframes: [{ x: 0, rotate: 0 }, { offset: 0.25, x: 0.05, rotate: 9 }, { x: 0, rotate: 0 }] }],
    }],
  };
  return { bytes: effectFile(manifest, [{ name: "images/big.gif", bytes: gif }]), size: gif.length };
}

function colourCostume() {
  return effectFile({
    format: "fluxtuber-effect", format_version: 1, id: "load-costume",
    name: { uk: "Колір", en: "Colour" }, icon: "builtin:star", caption: false,
    stacking: { mode: "restart" }, params: [],
    layers: [{ kind: "costume", duration_ms: 60000, source: { from: "filter", hue_deg: 120 },
      fallback: "skip", transition: { kind: "cut", ms: 0 } }],
  });
}

// Main-thread busy time and heap from the DevTools protocol.
async function metrics(cdp) {
  const { metrics: list } = await cdp.send("Performance.getMetrics");
  const get = (name) => (list.find((m) => m.name === name) || {}).value || 0;
  return { task: get("TaskDuration"), heap: get("JSHeapUsedSize") };
}

// Elements in the page now; detached ones the collector has not freed yet do not count.
const elements = (page) => page.evaluate(() => document.getElementsByTagName("*").length);

async function share(cdp, page, ms) {
  const before = await metrics(cdp);
  const start = Date.now();
  await page.waitForTimeout(ms);
  const after = await metrics(cdp);
  return (after.task - before.task) / ((Date.now() - start) / 1000);
}

async function main() {
  const big = gifThrow();
  await api("POST", "/api/effects/import", big.bytes, "application/x-fluxtuber-effect");
  await api("POST", "/api/effects/import", colourCostume(), "application/x-fluxtuber-effect");
  for (const [i, id] of PEOPLE.entries()) {
    await api("PUT", `/api/participants/${id}`, {
      display_name: `Load ${i + 1}`, avatar: "example-frames", visible: true,
    });
  }
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  // Counts object URLs the page makes and frees, to see that none is left behind.
  await page.addInitScript(() => {
    const live = new Set();
    const make = URL.createObjectURL.bind(URL);
    const free = URL.revokeObjectURL.bind(URL);
    URL.createObjectURL = (o) => { const u = make(o); live.add(u); return u; };
    URL.revokeObjectURL = (u) => { live.delete(u); free(u); };
    window.ftLiveUrls = () => live.size;
  });
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto(`${server}/overlay?only=${PEOPLE.join(",")}&sound=0`);
  await page.waitForFunction(() => document.querySelectorAll("#stage .avatar").length === 3);
  const cdp = await context.newCDPSession(page);
  await cdp.send("Performance.enable");
  await page.waitForTimeout(3000);
  const rest = await share(cdp, page, 3000);
  const before = { nodes: await elements(page), urls: await page.evaluate(() => window.ftLiveUrls()) };

  // The burst: one throw at all three, then five more one by one, within ten seconds.
  const burstStart = await metrics(cdp);
  const t0 = Date.now();
  await api("POST", "/api/effects", { effect: "load-costume", fluxer_user_id: PEOPLE[0] });
  await api("POST", "/api/effects", { effect: "load-throw" });
  for (let i = 0; i < 5; i++) {
    await page.waitForTimeout(1500);
    await api("POST", "/api/effects", { effect: "load-throw", fluxer_user_id: PEOPLE[i % 3] });
  }
  await page.waitForTimeout(10000 - (Date.now() - t0));
  const burstEnd = await metrics(cdp);
  const burst = (burstEnd.task - burstStart.task) / ((Date.now() - t0) / 1000);
  const peakHeap = burstEnd.heap;
  await page.waitForTimeout(2000);
  const after2s = await share(cdp, page, 2000);

  await api("POST", "/api/effects/stop", {});
  await page.waitForTimeout(1500);
  const after = { nodes: await elements(page), urls: await page.evaluate(() => window.ftLiveUrls()) };
  const result = {
    gif_kib: Math.round(big.size / 1024),
    rest_pct: +(rest * 100).toFixed(2),
    burst_pct: +(burst * 100).toFixed(2),
    after_2s_pct: +(after2s * 100).toFixed(2),
    heap_mb: +(peakHeap / 1e6).toFixed(1),
    nodes: [before.nodes, after.nodes],
    object_urls: [before.urls, after.urls],
  };
  console.log(JSON.stringify(result));
  try {
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    assert.ok(result.burst_pct <= 5, `the burst takes ${result.burst_pct} % of the main thread`);
    // Two seconds after the burst only the avatars' own blinking and the costume remain.
    assert.ok(result.after_2s_pct <= Math.max(0.2, result.rest_pct + 0.2),
      `${result.after_2s_pct} % two seconds after, ${result.rest_pct} % at rest`);
    assert.ok(result.heap_mb <= 10, `${result.heap_mb} MB of JS heap`);
    assert.strictEqual(after.nodes, before.nodes, "no page elements are left behind");
    assert.ok(after.urls <= before.urls, "no object URLs are left behind");
    console.log("effects under load in the browser: all checks passed");
  } finally {
    for (const id of PEOPLE) await api("DELETE", `/api/participants/${id}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
