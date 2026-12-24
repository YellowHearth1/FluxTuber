// Checks a trailing part (`drag`) in a real Chromium: while the whole avatar jumps once, the
// "tail" falls behind, stretches and turns, a springy "plume" swings past further than the tail,
// the body does not move on its own, and all are back where they were once the jump is over. Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar and one person
// (Fluxer ID 990041) and takes the person off the list again at the end. Usage:
//   node tools/browser/drag_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/drag_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990041";
const JUMP_PX = 40;
const JUMP_MS = 400;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A body and a tail that trails it, catching up in about a fifth of a second and stretching.
function avatar() {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Tail",
    canvas: { width: 100, height: 100 },
    avatar: { kind: "rig", parts: [
      { id: "body", image: "images/body.png", x: 50, y: 60, pivot_x: 30, pivot_y: 30, z: 0 },
      { id: "tail", parent: "body", image: "images/tail.png", x: 30, y: 0, pivot_x: 5, pivot_y: 0, z: 1,
        drag: { follow_ms: 200, stretch: 1, turn: 30 } },
      { id: "plume", parent: "body", image: "images/tail.png", x: 10, y: 0, pivot_x: 5, pivot_y: 0, z: 2,
        drag: { follow_ms: 200, stretch: 0, spring: 0.6 } },
    ] },
    effects: {
      bounce_on_talk: { height_px: JUMP_PX, duration_ms: JUMP_MS, kind: "start" },
      dim_when_silent: null, blink: null,
    },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: paintedPng(60, 60, () => [240, 160, 60, 255]) },
    { name: "images/tail.png", bytes: paintedPng(10, 30, () => [40, 40, 200, 255]) },
  ]);
}

// Where a picture is drawn inside the avatar: the y of its translate and its stretch, if any.
const placeOf = (t) => {
  const at = /translate\(([-0-9.e]+)px, ([-0-9.e]+)px\)/.exec(t);
  const stretch = /scale\([0-9.]+, ([0-9.]+)\)$/.exec(t.replace(/ translate\(.*$/, ""));
  const turn = /rotate\(([-0-9.e]+)deg\)/.exec(t);
  return { y: at ? Number(at[2]) : NaN, stretch: stretch ? Number(stretch[1]) : 1, turn: turn ? Number(turn[1]) : 0 };
};

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Tail", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(500);
    const read = () => page.$$eval("#stage .avatar img", (imgs) => imgs.map((i) => i.style.transform));
    const [bodyAtRest, tailAtRest, plumeAtRest] = (await read()).map(placeOf);

    await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: true });
    const tail = [], body = [], plume = [];
    const until = Date.now() + JUMP_MS + 600;
    while (Date.now() < until) {
      const [b, t, s] = (await read()).map(placeOf);
      body.push(b.y);
      tail.push(t);
      plume.push(s.y - plumeAtRest.y);
      await page.waitForTimeout(15);
    }
    await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: false });
    await page.waitForTimeout(2500);
    const [bodyAfter, tailAfter, plumeAfter] = (await read()).map(placeOf);

    const ys = tail.map((t) => t.y - tailAtRest.y);
    const seen = {
      behind: Math.round(Math.max(...ys)),
      ahead: Math.round(Math.min(...ys)),
      longest: Math.max(...tail.map((t) => t.stretch)),
      turned: Math.round(Math.max(...tail.map((t) => Math.abs(t.turn)))),
      bodyMoved: Math.max(...body.map((y) => Math.abs(y - bodyAtRest.y))),
      back: Math.abs(tailAfter.y - tailAtRest.y),
      plumeAhead: Math.round(Math.min(...plume)),
      plumeBack: Math.abs(plumeAfter.y - plumeAtRest.y),
    };
    assert.ok(seen.behind > 5, `the tail falls behind while the avatar rises: ${JSON.stringify(seen)}`);
    assert.ok(seen.ahead < -2, `and lags the other way as it comes down: ${JSON.stringify(seen)}`);
    assert.ok(seen.longest > 1.05, `the tail stretches while behind: ${JSON.stringify(seen)}`);
    assert.ok(seen.turned >= 3, `the tail turns while behind: ${JSON.stringify(seen)}`);
    assert.ok(seen.bodyMoved < 0.01, `the body moves only with the avatar: ${JSON.stringify(seen)}`);
    assert.ok(seen.back < 0.5 && tailAfter.stretch === 1 && tailAfter.turn === 0, `the tail is back: ${JSON.stringify(seen)}`);
    assert.ok(Math.abs(bodyAfter.y - bodyAtRest.y) < 0.01, "the body is back");
    assert.ok(seen.plumeAhead < seen.ahead - 3, `the springy plume swings past further: ${JSON.stringify(seen)}`);
    assert.ok(seen.plumeBack < 0.5, `the plume settles: ${JSON.stringify(seen)}`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`trailing parts in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
