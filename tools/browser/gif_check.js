// Checks ?gif= in a real Chromium. With restart, a talking picture that is an animated GIF
// (red for 0.4 s, then blue) starts from red each time the person starts to talk; without the
// option it goes on from where it was. With once, a GIF that loops red and blue stops on blue.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds two avatars and two people
// (Fluxer IDs 990002 and 990003) and takes them off the list again at the end. Usage:
//   node tools/browser/gif_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { animatedGif } = require(path.join(__dirname, "test_gif.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/gif_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990002";
const LOOPER = "990003";
const SIDE = 32;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

function gifAvatar(name, frames) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "frames", idle: "images/idle.png", talk: "images/talk.gif" },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/idle.png", bytes: paintedPng(SIDE, SIDE, () => [0, 160, 0, 255]) },
    { name: "images/talk.gif", bytes: animatedGif(SIDE, SIDE, frames) },
  ]);
}

// The colour the overlay shows now, as "red", "blue", "green" or what it is. A canvas draws
// only the first frame of an animated picture, so this reads a screenshot instead.
async function colour(page) {
  const box = await page.$eval("#stage .avatar", (a) => {
    const r = a.getBoundingClientRect();
    return { x: r.x + r.width / 2 - 2, y: r.y + r.height / 2 - 2, width: 4, height: 4 };
  });
  const shot = (await page.screenshot({ clip: box })).toString("base64");
  return page.evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = c.height = 4;
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    const [r, gr, b] = g.getImageData(2, 2, 1, 1).data;
    return r > 200 && b < 50 ? "red" : b > 200 && r < 50 ? "blue" : gr > 100 && r < 50 ? "green" : `${r},${gr},${b}`;
  }, shot);
}

// Talks long enough for the GIF to turn blue, pauses, talks again: the colour just after.
async function secondStart(page) {
  await page.goto(`${server}/overlay${page.ftQuery}`);
  await page.waitForSelector("#stage .avatar img");
  await page.waitForTimeout(600);
  const speak = (on) => api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: on });
  await speak(true);
  await page.waitForTimeout(1200);
  const first = await colour(page);
  await speak(false);
  await page.waitForTimeout(400);
  await speak(true);
  await page.waitForTimeout(150);
  const again = await colour(page);
  await speak(false);
  return { first, again };
}

// The colours seen while the looping person talks for a while, a little after the start.
async function colours(page, query) {
  await page.goto(`${server}/overlay?only=${LOOPER}${query}`);
  await page.waitForSelector("#stage .avatar img");
  await page.waitForTimeout(600);
  await api("POST", "/api/speaking", { fluxer_user_id: LOOPER, speaking: true });
  await page.waitForTimeout(800);
  const seen = new Set();
  for (let i = 0; i < 8; i++) {
    seen.add(await colour(page));
    await page.waitForTimeout(120);
  }
  await api("POST", "/api/speaking", { fluxer_user_id: LOOPER, speaking: false });
  return [...seen].sort();
}

async function main() {
  const red = [255, 0, 0];
  const blue = [0, 0, 255];
  const { id } = await api("POST", "/api/avatars",
    gifAvatar("GIF check", [{ rgb: red, ms: 400 }, { rgb: blue, ms: 5000 }]), "application/x-fluxtuber");
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "GIF", avatar: id, visible: true });
  const looping = await api("POST", "/api/avatars",
    gifAvatar("GIF loop", [{ rgb: red, ms: 300 }, { rgb: blue, ms: 300 }]), "application/x-fluxtuber");
  await api("PUT", `/api/participants/${LOOPER}`, { display_name: "Loop", avatar: looping.id, visible: true });
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    page.ftQuery = `?only=${PERSON}&gif=restart`;
    const restarted = await secondStart(page);
    page.ftQuery = `?only=${PERSON}`;
    const plain = await secondStart(page);
    assert.strictEqual(restarted.first, "blue", "the GIF plays on while talking");
    assert.strictEqual(restarted.again, "red", "gif=restart starts it again");
    assert.strictEqual(plain.again, "blue", "without gif=restart it goes on");
    const loop = await colours(page, "");
    const once = await colours(page, "&gif=once");
    assert.deepStrictEqual(loop, ["blue", "red"], "a looping GIF goes round");
    assert.deepStrictEqual(once, ["blue"], "gif=once stops on the last frame");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`GIF playback in the browser: all checks passed (${JSON.stringify({ restarted, plain, loop, once })})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await api("DELETE", `/api/participants/${LOOPER}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
