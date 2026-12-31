// Checks the avatar's light (docs/FORMAT.md, `effects.light`, an expression's `light` and a
// part's `normal_map`) in a real Chromium: a part near the light is drawn brighter on its own
// canvas, a part with a normal map only where it faces the light, an expression that turns the
// light off shows the parts as drawn, and one with its own light lights them its way.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one avatar and one person
// (Fluxer ID 990040) and takes the person off the list again at the end. Usage:
//   node tools/browser/light_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/light_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990040";

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// Two grey 40 × 40 squares side by side, the light at the left edge of the canvas. The right
// square has a normal map whose left half faces left and right half faces the viewer. A third
// square above it faces left all over but is mirrored, so it faces right, away from the light.
function avatar() {
  const light = { x: 0, y: 100, radius_px: 400, color: "#ffffff", energy: 1 };
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Lamp",
    canvas: { width: 200, height: 200 },
    avatar: { kind: "rig", parts: [
      { id: "plain", image: "images/grey.png", x: 60, y: 100, pivot_x: 20, pivot_y: 20, z: 0 },
      { id: "round", image: "images/grey.png", normal_map: "images/normals.png", x: 140, y: 100, pivot_x: 20, pivot_y: 20, z: 1 },
      { id: "mirrored", image: "images/grey.png", normal_map: "images/left.png", x: 140, y: 40, pivot_x: 20, pivot_y: 20, z: 2, flip_x: true },
    ] },
    expressions: [
      { name: "dark", light_off: true },
      { name: "red", light: { ...light, color: "#ff0000" } },
    ],
    effects: { bounce_on_talk: null, dim_when_silent: null, blink: null, light },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/grey.png", bytes: paintedPng(40, 40, () => [100, 100, 100, 255]) },
    { name: "images/left.png", bytes: paintedPng(40, 40, () => [0, 128, 128, 255]) },
    { name: "images/normals.png", bytes: paintedPng(40, 40, (x) => (x < 20 ? [0, 128, 128, 255] : [128, 128, 255, 255])) },
  ]);
}

// The colour of the pixel at (x, y) of each part's canvas, in the order of the parts.
const colours = (page, x, y) => page.$$eval("#stage canvas.shade", (cs, [px, py]) =>
  cs.map((c) => [...c.getContext("2d").getImageData(px, py, 1, 1).data.slice(0, 3)]), [x, y]);

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const made = await api("POST", "/api/avatars", avatar(), "application/x-fluxtuber");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Lamp", avatar: made.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForFunction(() => document.querySelectorAll("#stage canvas.shade").length === 3);
    await page.waitForTimeout(500);
    const hidden = await page.$$eval("#stage .avatar img", (is) => is.map((i) => getComputedStyle(i).visibility));
    assert.deepStrictEqual(hidden, ["hidden", "hidden", "hidden"], "the pictures themselves are hidden");

    // The plain square is 40 to 80 pixels from the light, inside its full quarter: twice as
    // bright everywhere.
    const [plainLeft, roundLeft, mirroredLeft] = await colours(page, 2, 20);
    const [plainRight, roundRight, mirroredRight] = await colours(page, 38, 20);
    assert.deepStrictEqual(plainLeft, [200, 200, 200], `lit: ${plainLeft}`);
    assert.deepStrictEqual(plainRight, [200, 200, 200], `lit: ${plainRight}`);
    // The square with a normal map is lit only on its half that faces the light.
    assert.ok(roundLeft[0] > 180, `the half facing the light: ${roundLeft}`);
    assert.deepStrictEqual(roundRight, [100, 100, 100], `the flat half: ${roundRight}`);
    // Mirrored, the square that faces left in its normal map faces away from the light.
    assert.deepStrictEqual([mirroredLeft, mirroredRight], [[100, 100, 100], [100, 100, 100]], "a mirrored part faces the other way");

    await api("PUT", `/api/people/${PERSON}/expression`, { expression: "dark" });
    await page.waitForTimeout(400);
    assert.deepStrictEqual((await colours(page, 2, 20))[0], [100, 100, 100], "no light in the dark expression");
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: "red" });
    await page.waitForTimeout(400);
    assert.deepStrictEqual((await colours(page, 2, 20))[0], [200, 100, 100], "a red light adds red only");
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: null });
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("the light in the browser: all checks passed");
  } finally {
    await fetch(`${server}/api/participants/${PERSON}`, { method: "DELETE" });
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
