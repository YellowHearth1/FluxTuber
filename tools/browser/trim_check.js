// Checks that trimming see-through edges off an avatar's pictures on upload changes nothing on
// screen (crates/fluxtuber-import/src/trim.rs): the same rig of full-canvas layers, uploaded
// (and so trimmed) and then put back untrimmed under the same id, must look the same in the
// overlay while talking and while silent. The browser smooths the edges of a turned or sized
// picture a little differently when the picture is smaller, so each colour may differ by a few
// steps on edges, and nowhere by more. Not part of check.sh, for the same reason as
// pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds an avatar and one person
// (Fluxer ID 990034) and takes the person off the list again at the end. Usage:
//   node tools/browser/trim_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/trim_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990034";
const SIDE = 200;

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A full-canvas layer with one soft-edged blob drawn in it, the rest see-through.
function blob(cx, cy, r, rgb) {
  return paintedPng(SIDE, SIDE, (x, y) => {
    const d = Math.hypot(x - cx, y - cy);
    const a = d < r ? 255 : d < r + 3 ? Math.round(255 * (r + 3 - d) / 3) : 0;
    return [...rgb, a];
  });
}

function avatar() {
  const layer = (id, z, extra = {}) => ({ id, image: `images/${id}.png`, z, ...extra });
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Trim",
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [
      layer("body", 0),
      layer("eye", 1, { rotation_deg: 20, scale: 1.2, pivot_x: 120, pivot_y: 70, x: 120, y: 70 }),
      layer("shut", 2, { mouth: "closed" }),
      layer("open", 3, { mouth: "open" }),
    ] },
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/body.png", bytes: blob(100, 110, 60, [240, 160, 60]) },
    { name: "images/eye.png", bytes: blob(120, 70, 9, [20, 20, 20]) },
    { name: "images/shut.png", bytes: blob(100, 140, 6, [120, 20, 20]) },
    { name: "images/open.png", bytes: blob(100, 145, 14, [200, 40, 40]) },
  ]);
}

async function shot(page) {
  await page.goto(`${server}/overlay?only=${PERSON}`);
  await page.waitForSelector("#stage .avatar img");
  await page.waitForTimeout(500);
  const box = await page.$eval("#stage .avatar", (a) => {
    const r = a.getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  });
  return page.screenshot({ clip: box, omitBackground: true });
}

// The biggest difference of one colour channel between two screenshots of the same size, with
// colours weighed by how see-through they are: a nearly clear edge pixel says little about its
// colour.
function widestDifference(page, a, b) {
  return page.evaluate(async ([a, b]) => {
    const pixels = async (data) => {
      const img = new Image();
      img.src = `data:image/png;base64,${data}`;
      await img.decode();
      const c = document.createElement("canvas");
      c.width = img.width;
      c.height = img.height;
      const g = c.getContext("2d");
      g.drawImage(img, 0, 0);
      return g.getImageData(0, 0, c.width, c.height).data;
    };
    const [pa, pb] = [await pixels(a), await pixels(b)];
    if (pa.length !== pb.length) return 255;
    let widest = 0;
    for (let i = 0; i < pa.length; i += 4) {
      for (let c = 0; c < 4; c++) {
        const weigh = (p) => (c === 3 ? p[i + 3] : (p[i + c] * p[i + 3]) / 255);
        widest = Math.max(widest, Math.round(Math.abs(weigh(pa) - weigh(pb))));
      }
    }
    return widest;
  }, [a.toString("base64"), b.toString("base64")]);
}

// Most a colour channel may differ on smoothed edges.
const EDGE = 16;

async function both(page) {
  const silent = await shot(page);
  await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: true });
  const talking = await shot(page);
  await api("POST", "/api/speaking", { fluxer_user_id: PERSON, speaking: false });
  return { silent, talking };
}

async function main() {
  const file = avatar();
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext({ viewport: { width: 400, height: 400 } })).newPage();
  try {
    const { id, trimmed } = await api("POST", "/api/avatars", file, "application/x-fluxtuber");
    assert.strictEqual(trimmed, 4, "every layer is trimmed");
    const stored = new Uint8Array(await (await fetch(`${server}/api/avatars/${id}/file`)).arrayBuffer());
    assert.ok(stored.length < file.length, `the stored file is not bigger: ${stored.length} of ${file.length} bytes`);
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Trim", avatar: id, visible: true });
    const cut = await both(page);
    await api("PUT", `/api/avatars/${id}/file`, file, "application/x-fluxtuber");
    const whole = await both(page);
    if (process.env.TRIM_SHOTS) {
      const fs = require("fs");
      for (const [k, v] of Object.entries({ cutSilent: cut.silent, wholeSilent: whole.silent, cutTalking: cut.talking, wholeTalking: whole.talking })) fs.writeFileSync(`${process.env.TRIM_SHOTS}/${k}.png`, v);
    }
    const silent = await widestDifference(page, cut.silent, whole.silent);
    const talking = await widestDifference(page, cut.talking, whole.talking);
    assert.ok(silent <= EDGE, `silent: the trimmed avatar looks the same, at most ${silent} apart`);
    assert.ok(talking <= EDGE, `talking: the trimmed avatar looks the same, at most ${talking} apart`);
    assert.ok(await widestDifference(page, cut.silent, cut.talking) > 100, "the two looks differ, so the check sees something");
    console.log(`trimmed pictures in the browser: all checks passed (file ${file.length} -> ${stored.length} bytes, at most ${Math.max(silent, talking)} apart)`);
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
