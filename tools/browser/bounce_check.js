// Checks how avatars move with the voice in a real Chromium (docs/FORMAT.md): the three kinds
// of jump while talking (`bounce_on_talk`: `start` jumps once, `rhythm` jumps again and again,
// `loudness` rises to the loudness the microphone socket reports and comes down when the person
// is quiet), and screaming (`scream`: a scream picture or mouth while very loud, with shaking,
// and back to talking a moment after), a part with `ignore_bounce` that stays put while the
// rest rises, and one jump when the expression changes (`bounce_on_mood`). Talk is sent over /api/mic the way the microphone page sends it. Not part of check.sh, for the same reason as pages_check.js.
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

const pixel = (rgb) => paintedPng(SIDE, SIDE, () => [...rgb, 255]);

function pack(manifest, pictures) {
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    ...Object.entries(pictures).map(([name, bytes]) => ({ name, bytes })),
  ]);
}

// A one-picture avatar that jumps the given way, with no dimming so only the jump changes.
function avatar(kind) {
  return pack({
    format: "fluxtuber-avatar", format_version: 1, name: `Bounce ${kind}`,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "frames", idle: "images/a.png", talk: "images/a.png" },
    effects: { bounce_on_talk: { height_px: HEIGHT, duration_ms: JUMP_MS, kind }, dim_when_silent: null, blink: null },
  }, { "images/a.png": pixel([80, 160, 240]) });
}

// A one-picture avatar that blinks often and squashes by a third of its height at every blink.
function squasher() {
  return pack({
    format: "fluxtuber-avatar", format_version: 1, name: "Squash",
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "frames", idle: "images/a.png", talk: "images/a.png", blink: "images/a.png" },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: { interval_ms: 500, duration_ms: 100 }, squish_on_blink: 0.3 },
  }, { "images/a.png": pixel([80, 160, 240]) });
}

// Avatars that scream from loudness 0.5 and shake by SHAKE pixels: one of whole pictures, one
// of parts with a talking mouth and a scream mouth.
const SHAKE = 6;
const SCREAM = { level: 0.5, shake_px: SHAKE };
function screamer(kind) {
  const effects = { bounce_on_talk: null, dim_when_silent: null, blink: null, scream: SCREAM };
  const base = { format: "fluxtuber-avatar", format_version: 1, name: `Scream ${kind}`, canvas: { width: SIDE, height: SIDE }, effects };
  if (kind === "frames") {
    return pack({ ...base, avatar: { kind: "frames", idle: "images/idle.png", talk: "images/talk.png", scream: "images/scream.png" } },
      { "images/idle.png": pixel([0, 0, 255]), "images/talk.png": pixel([0, 255, 0]), "images/scream.png": pixel([255, 0, 0]) });
  }
  const part = (id, extra) => ({ id, image: `images/${id}.png`, x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, ...extra });
  return pack({ ...base, avatar: { kind: "rig", parts: [
    part("idle", { mouth: "closed", z: 0 }),
    part("talk", { mouth: "open", z: 1 }),
    part("scream", { mouth: "open", scream: "open", z: 2 }),
  ] } }, { "images/idle.png": pixel([0, 0, 255]), "images/talk.png": pixel([0, 255, 0]), "images/scream.png": pixel([255, 0, 0]) });
}

// A rig that rises with the voice, with a desk that stays put (`ignore_bounce`).
function withDesk() {
  const part = (id, extra) => ({ id, image: `images/${id}.png`, x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, ...extra });
  return pack({
    format: "fluxtuber-avatar", format_version: 1, name: "Desk", canvas: { width: SIDE, height: SIDE },
    effects: { bounce_on_talk: { height_px: HEIGHT, duration_ms: JUMP_MS, kind: "loudness" }, dim_when_silent: null, blink: null },
    avatar: { kind: "rig", parts: [part("body", { z: 0 }), part("desk", { z: 1, ignore_bounce: true })] },
  }, { "images/body.png": pixel([0, 0, 255]), "images/desk.png": pixel([120, 80, 40]) });
}

// A rig that jumps when its expression changes (`bounce_on_mood`), with a "sad" expression.
function moody() {
  const part = (id, extra) => ({ id, image: `images/${id}.png`, x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, ...extra });
  return pack({
    format: "fluxtuber-avatar", format_version: 1, name: "Moody", canvas: { width: SIDE, height: SIDE },
    effects: { bounce_on_talk: { height_px: HEIGHT, duration_ms: JUMP_MS }, bounce_on_mood: true, dim_when_silent: null, blink: null },
    avatar: { kind: "rig", parts: [part("body", { z: 0 }), part("tear", { z: 1 })] },
    expressions: [{ name: "sad", show: ["tear"] }],
  }, { "images/body.png": pixel([0, 0, 255]), "images/tear.png": pixel([0, 200, 255]) });
}

// Where each of the avatar's pictures is on the screen now, by file name: top edge in pixels.
const tops = (page) => page.$$eval("#stage .avatar img", (imgs) => Object.fromEntries(imgs.map((i) =>
  [decodeURIComponent(i.src).match(/(body|desk)\.png/)?.[1], i.getBoundingClientRect().top])));

// Which of the avatar's pictures show now, by the name of their file.
const showing = (page) => page.$$eval("#stage .avatar img", (imgs) => imgs
  .filter((i) => i.style.display !== "none" && i.style.opacity !== "0")
  .map((i) => decodeURIComponent(i.src).match(/(idle|talk|scream)\.png/)?.[1])
  .filter(Boolean)
  .sort()
  .join(","));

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
    const m = /translate\((-?[\d.]+)px, (-?[\d.]+)px\) scale\(([\d.]+)\)/.exec(canvas.style.transform || "");
    const s = m ? Number(m[3]) : 1;
    window.lifts.push({ at: performance.now(), lift: m ? -Number(m[2]) / s : 0, dx: m ? Number(m[1]) / s : 0 });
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
    for (const kind of ["frames", "rig"]) {
      const { id } = await api("POST", "/api/avatars", screamer(kind), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Scream", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await record(page);
      say(mic, true, 0.3);
      await sleep(300);
      assert.strictEqual(await showing(page), "talk", `${kind}: quiet talk shows the talking picture`);
      say(mic, true, 0.9);
      await sleep(300);
      const pictures = await showing(page);
      await lifts(page);
      await sleep(400);
      const shakes = (await lifts(page)).map((l) => l.dx);
      const widest = Math.max(...shakes.map(Math.abs));
      seen[`scream ${kind}`] = { pictures, widest: Math.round(widest * 10) / 10 };
      assert.strictEqual(pictures, "scream", `${kind}: screaming shows the scream picture alone`);
      assert.ok(widest > SHAKE / 2 && widest <= SHAKE + 0.01, `${kind}: shakes up to ${widest}, not about ${SHAKE}`);
      say(mic, true, 0.3);
      await sleep(600);
      assert.strictEqual(await showing(page), "talk", `${kind}: back to talking after the scream`);
      const calm = (await lifts(page)).at(-1).dx;
      assert.ok(Math.abs(calm) < 0.01, `${kind}: still again, at ${calm}`);
      say(mic, false, 0);
      await sleep(300);
      assert.strictEqual(await showing(page), "idle", `${kind}: quiet`);
    }
    {
      const { id } = await api("POST", "/api/avatars", withDesk(), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Desk", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await sleep(300);
      const rest = await tops(page);
      say(mic, true, 0.8);
      await sleep(600);
      const up = await tops(page);
      const scale = await page.$eval("#stage .avatar .canvas", (c) => Number(/scale\(([\d.]+)\)/.exec(c.style.transform)[1]));
      const rose = { body: rest.body - up.body, desk: rest.desk - up.desk };
      seen.desk = { body: Math.round(rose.body / scale), desk: Math.round(rose.desk / scale) };
      assert.ok(Math.abs(rose.body / scale - 0.8 * HEIGHT) < 1.5, `the body rises: ${JSON.stringify(seen.desk)}`);
      assert.ok(Math.abs(rose.desk) < 0.5, `the desk stays put: ${JSON.stringify(seen.desk)}`);
      say(mic, false, 0);
      await sleep(400);
    }
    {
      const { id } = await api("POST", "/api/avatars", moody(), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Moody", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await record(page);
      await sleep(300);
      await api("PUT", `/api/people/${PERSON}/expression`, { expression: "sad" });
      await sleep(JUMP_MS + 400);
      const sad = jumps(await lifts(page));
      await api("PUT", `/api/people/${PERSON}/expression`, { expression: "sad" });
      await sleep(JUMP_MS + 400);
      const again = jumps(await lifts(page));
      await api("PUT", `/api/people/${PERSON}/expression`, { expression: null });
      await sleep(JUMP_MS + 400);
      const back = jumps(await lifts(page));
      seen.mood = { sad, again, back };
      assert.deepStrictEqual(seen.mood, { sad: 1, again: 0, back: 1 }, "one jump per change, none for the same mood");
    }
    {
      const { id } = await api("POST", "/api/avatars", squasher(), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Squash", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      const heights = new Set();
      for (let i = 0; i < 60; i++) {
        const t = await page.$eval("#stage .avatar .canvas", (c) => c.style.transform);
        const m = /scale\(1, ([0-9.]+)\)/.exec(t);
        heights.add(!m ? "drawn" : Number(m[1]) < 0.95 ? "lower" : Number(m[1]) > 1.05 ? "taller" : "near");
        await sleep(20);
      }
      seen.squash = [...heights].sort();
      assert.ok(heights.has("lower") && heights.has("taller") && heights.has("drawn"), `squashes at blinks: ${seen.squash}`);
    }
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`the avatar and the voice in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    mic.close();
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
