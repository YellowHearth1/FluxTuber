// Checks the three kinds of jump while talking in a real Chromium (docs/FORMAT.md,
// `bounce_on_talk`): `start` jumps once, `rhythm` jumps again and again, and `loudness` rises
// to the loudness the microphone socket reports and comes down when the person is quiet. Talk
// is sent over /api/mic the way the microphone page sends it. Not part of check.sh, for the same
// reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990032) and takes the person off the list again at the end. Usage:
//   node tools/browser/bounce_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/bounce_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990032";
const SIDE = 40;
const HEIGHT = 50;
const JUMP_MS = 200;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A one-picture avatar that jumps the given way, with no dimming so only the jump changes.
function avatar(kind) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: `Bounce ${kind}`,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "frames", idle: "images/a.png", talk: "images/a.png" },
    effects: { bounce_on_talk: { height_px: HEIGHT, duration_ms: JUMP_MS, kind }, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/a.png", bytes: paintedPng(SIDE, SIDE, () => [80, 160, 240, 255]) },
  ]);
}

function micSocket() {
  const socket = new WebSocket(`${server.replace(/^http/, "ws")}/api/mic`);
  return new Promise((done) => { socket.onopen = () => done(socket); });
}

const say = (socket, speaking, level) =>
  socket.send(JSON.stringify({ t: "mic", fluxer_user_id: PERSON, speaking, level }));

// Starts recording how high the avatar stands on every frame, in canvas pixels.
const record = (page) => page.evaluate(() => {
  window.lifts = [];
  const canvas = document.querySelector("#stage .avatar .canvas");
  const step = () => {
    const m = /translateY\((-?[\d.]+)px\) scale\(([\d.]+)\)/.exec(canvas.style.transform || "");
    window.lifts.push({ at: performance.now(), lift: m ? -Number(m[1]) / Number(m[2]) : 0 });
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
});
const lifts = (page) => page.evaluate(() => window.lifts.splice(0));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// Jumps in a recording: times the avatar went near the top after being near the floor. At
// about 60 frames a second a quick jump may never be drawn exactly on the floor, so "near"
// leaves room for that.
function jumps(samples) {
  let count = 0;
  let down = true;
  for (const { lift } of samples) {
    if (down && lift > HEIGHT * 0.8) { count++; down = false; }
    if (lift < HEIGHT * 0.3) down = true;
  }
  return count;
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  const mic = await micSocket();
  const seen = {};
  try {
    for (const kind of ["start", "rhythm", "loudness"]) {
      const { id } = await api("POST", "/api/avatars", avatar(kind), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Bounce", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await record(page);
      await sleep(200);
      say(mic, true, 0.8);
      await sleep(1000);
      const loud = await lifts(page);
      seen[kind] = { jumps: jumps(loud), end: Math.round(loud.at(-1).lift) };
      if (kind === "start") {
        assert.strictEqual(seen[kind].jumps, 1, `start jumps once: ${JSON.stringify(seen[kind])}`);
        assert.ok(seen[kind].end < 1, "and stands still after it");
      }
      if (kind === "rhythm") {
        assert.ok(seen[kind].jumps >= 4, `rhythm keeps jumping: ${JSON.stringify(seen[kind])}`);
      }
      if (kind === "loudness") {
        const want = 0.8 * HEIGHT;
        assert.ok(Math.abs(loud.at(-1).lift - want) < 1.5, `loud: stands at ${loud.at(-1).lift}, not ${want}`);
        say(mic, true, 0.2);
        await sleep(500);
        const soft = (await lifts(page)).at(-1).lift;
        seen[kind].soft = Math.round(soft);
        assert.ok(Math.abs(soft - 0.2 * HEIGHT) < 1.5, `soft: stands at ${soft}`);
      }
      say(mic, false, 0);
      await sleep(600);
      const quiet = (await lifts(page)).at(-1).lift;
      assert.ok(quiet < 0.5, `${kind}: back down when quiet, at ${quiet}`);
    }
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`jumps while talking in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    mic.close();
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
