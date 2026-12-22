// Checks rig parts' blend modes, opacity and tint in a real Chromium: a red square over a grey
// one must come out red with "normal", dark red with "multiply", pink at half opacity, light
// pink with "screen" and half as bright with a grey tint. Not part of check.sh, for the same
// reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds avatars and one person
// (Fluxer ID 990004) and takes the person off the list again at the end. Usage:
//   node tools/browser/blend_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/blend_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990004";
const SIDE = 40;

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
function rig(name, top) {
  const part = (id, image, z, extra = {}) => ({
    id, name: id, image, x: SIDE / 2, y: SIDE / 2, pivot_x: SIDE / 2, pivot_y: SIDE / 2, z, ...extra,
  });
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name,
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "rig", parts: [part("base", "images/grey.png", 0), part("top", "images/red.png", 1, top)] },
    effects: { bounce_px: 0, dim_when_silent: 1 },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/grey.png", bytes: paintedPng(SIDE, SIDE, () => [200, 200, 200, 255]) },
    { name: "images/red.png", bytes: paintedPng(SIDE, SIDE, () => [255, 0, 0, 255]) },
  ]);
}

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

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  const seen = {};
  try {
    for (const [name, top, want] of [
      ["normal", {}, [255, 0, 0, 255]],
      ["multiply", { blend: "multiply" }, [200, 0, 0, 255]],
      ["half", { opacity: 0.5 }, [228, 100, 100, 255]],
      ["screen", { blend: "screen" }, [255, 200, 200, 255]],
      ["tint", { tint: "#808080" }, [128, 0, 0, 255]],
    ]) {
      const { id } = await api("POST", "/api/avatars", rig(`Blend ${name}`, top), "application/x-fluxtuber");
      await api("PUT", `/api/participants/${PERSON}`, { display_name: "Blend", avatar: id, visible: true });
      await page.goto(`${server}/overlay?only=${PERSON}`);
      await page.waitForSelector("#stage .avatar img");
      await page.waitForTimeout(600);
      seen[name] = await middle(page);
      assert.ok(near(seen[name], want), `${name}: ${seen[name]} is not ${want}`);
    }
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log(`blend modes in the browser: all checks passed (${JSON.stringify(seen)})`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
