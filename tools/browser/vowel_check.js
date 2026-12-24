// Checks vowel mouths (`vowel` on a part) in a real Chromium: while the person talks, the mouth
// for the vowel heard shows in place of the plain talking mouth, a vowel without its own mouth
// shows the plain one, and quiet shows the closed mouth. The vowel is sent the way a local tool
// would, through POST /api/speaking. Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar and one person
// (Fluxer ID 990043) and takes the person off the list again at the end. Usage:
//   node tools/browser/vowel_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/vowel_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990043";

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A face with a closed mouth, a plain talking mouth and mouths for "a" and "o".
function avatar() {
  const mouth = (id, extra) => ({ id, parent: "face", image: `images/${id}.png`, x: 0, y: 20, pivot_x: 10, pivot_y: 5, z: 1, ...extra });
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Vowels",
    canvas: { width: 100, height: 100 },
    avatar: { kind: "rig", parts: [
      { id: "face", image: "images/face.png", x: 50, y: 50, pivot_x: 30, pivot_y: 30, z: 0 },
      mouth("closed", { mouth: "closed" }),
      mouth("open", { mouth: "open" }),
      mouth("a", { mouth: "open", vowel: "a" }),
      mouth("o", { mouth: "open", vowel: "o" }),
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  const png = (w, h, rgb) => paintedPng(w, h, () => [...rgb, 255]);
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/face.png", bytes: png(60, 60, [240, 200, 160]) },
    { name: "images/closed.png", bytes: png(20, 10, [0, 0, 0]) },
    { name: "images/open.png", bytes: png(20, 10, [200, 0, 0]) },
    { name: "images/a.png", bytes: png(20, 10, [0, 160, 0]) },
    { name: "images/o.png", bytes: png(20, 10, [0, 0, 200]) },
  ]);
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });
  try {
    const { id } = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Vowels", avatar: id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForSelector("#stage .avatar img");
    await page.waitForTimeout(400);
    // The mouths shown, by their part's id.
    const mouths = () => page.$$eval("#stage .avatar img", (imgs) => imgs
      .filter((i) => i.style.display !== "none" && i.ftPart && i.ftPart.id !== "face")
      .map((i) => i.ftPart.id));
    const say = async (speaking, vowel) => {
      await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking, vowel });
      await page.waitForTimeout(250);
      return mouths();
    };
    const seen = {
      quiet: await mouths(),
      talking: await say(true, null),
      a: await say(true, "a"),
      o: await say(true, "o"),
      e: await say(true, "e"),
      quietAgain: await say(false, "a"),
      talkingAgain: await say(true, null),
    };
    assert.deepStrictEqual(seen.quiet, ["closed"], JSON.stringify(seen));
    assert.deepStrictEqual(seen.talking, ["open"], JSON.stringify(seen));
    assert.deepStrictEqual(seen.a, ["a"], JSON.stringify(seen));
    assert.deepStrictEqual(seen.o, ["o"], JSON.stringify(seen));
    assert.deepStrictEqual(seen.e, ["open"], `no mouth for e: ${JSON.stringify(seen)}`);
    assert.deepStrictEqual(seen.quietAgain, ["closed"], JSON.stringify(seen));
    assert.deepStrictEqual(seen.talkingAgain, ["open"], `the vowel is gone after a pause: ${JSON.stringify(seen)}`);
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`vowel mouths in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: false }).catch(() => {});
    await api("DELETE", `/api/participants/${PERSON}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
