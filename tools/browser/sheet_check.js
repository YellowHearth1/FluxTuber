// Checks sprite sheets (docs/FORMAT.md, `sheet`) in a real Chromium: a part whose picture holds
// four coloured frames side by side shows one frame at a time, at one frame's size, and steps
// through red, green, blue and white; with fps 0 it stays on the frame it names; a talking mouth
// with `restart` starts from red again each time speech starts. Not part of
// check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990036) and takes the person off the list again at the end. Usage:
//   node tools/browser/sheet_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/sheet_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990036";
const SIDE = 40;
const COLORS = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 255, 255, 255]];

// An avatar of one part whose picture is four frames of SIDE × SIDE side by side.
function avatar(name, sheet, mouth) {
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [{
      id: "body", name: "body", image: "images/sheet.png",
      x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, sheet, ...(mouth ? { mouth } : {}),
    }] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/sheet.png", bytes: paintedPng(SIDE * 4, SIDE, (x) => COLORS[Math.floor(x / SIDE)]) },
  ]);
}

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A rig of a grey square with a red square on top, mixed as `top` says.
// The colour in the middle of the avatar, read from a screenshot so the browser's own
// compositing is what is checked.
async function middle(page) {
  const box = await page.$eval("#stage .avatar", (a) => {
    const r = a.getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 2) - 1, y: Math.round(r.y + r.height / 2) - 1, width: 2, height: 2 };
  });
  const shot = (await page.screenshot({ clip: box, omitBackground: true })).toString("base64");
  return page.evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = c.height = 2;
    c.getContext("2d").drawImage(img, 0, 0);
    return [...c.getContext("2d").getImageData(1, 1, 1, 1).data];
  }, shot);
}

const near = (got, want) => got.every((v, i) => Math.abs(v - want[i]) <= 4);

const name = (rgba) => ["red", "green", "blue", "white"][COLORS.findIndex((c) => near(rgba, c))] || String(rgba);

async function show(page, sheet, label, mouth) {
  const { id } = await api("POST", "/api/avatars", avatar(label, sheet, mouth), "application/x-fluxtuber");
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Sheet", avatar: id, visible: true });
  await page.goto(`${server}/overlay?only=${PERSON}`);
  await page.waitForFunction(() => {
    const img = document.querySelector("#stage .avatar img");
    return img && img.complete && img.naturalWidth > 0;
  });
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  const seen = {};
  try {
    await show(page, { columns: 4, fps: 5 }, "Sheet playing");
    const size = await page.$eval("#stage .avatar img", (i) => [i.naturalWidth, i.naturalHeight]);
    assert.deepStrictEqual(size, [SIDE, SIDE], "one frame at a time, at one frame's size");
    const colours = new Set();
    for (let i = 0; i < 14; i++) {
      colours.add(name(await middle(page)));
      await page.waitForTimeout(100);
    }
    seen.playing = [...colours].sort();
    assert.deepStrictEqual(seen.playing, ["blue", "green", "red", "white"], "every frame shows");

    await show(page, { columns: 4, fps: 0, frame: 2 }, "Sheet still");
    const still = new Set();
    for (let i = 0; i < 5; i++) {
      still.add(name(await middle(page)));
      await page.waitForTimeout(150);
    }
    seen.still = [...still];
    assert.deepStrictEqual(seen.still, ["blue"], "fps 0 stands still on the frame it names");

    // A mouth that opens: played once, from the start each time speech starts.
    const talk = (speaking) => api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking });
    await show(page, { columns: 4, fps: 5, once: true, restart: true }, "Sheet mouth", "open");
    await talk(true);
    await page.waitForTimeout(1200);
    const opened = name(await middle(page));
    await talk(false);
    await page.waitForTimeout(400);
    await talk(true);
    await page.waitForTimeout(80);
    const again = name(await middle(page));
    await talk(false);
    seen.restart = [opened, again];
    assert.deepStrictEqual(seen.restart, ["white", "red"], "stays on its last frame, then starts over");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`sprite sheets in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
