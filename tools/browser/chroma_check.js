// Uploads a picture avatar drawn on a green background, removes the background with the
// control page's "Remove background" panel in a real Chromium, and checks that the overlay
// then draws the background see-through and the figure solid. Not part of check.sh, for the
// same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one avatar and one person
// (Fluxer ID 990001) and takes the person off the list again at the end. Usage:
//   node tools/browser/chroma_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { paintedPng } = require(path.join(__dirname, "..", "editor", "test_png.js"));
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/chroma_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990001";
const SIDE = 64;
const GREEN = [0, 255, 0, 255];
const RED = [200, 30, 30, 255];

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// A frames avatar: a red disc on green.
function greenAvatar() {
  const picture = paintedPng(SIDE, SIDE, (x, y) =>
    (x - SIDE / 2) ** 2 + (y - SIDE / 2) ** 2 < (SIDE / 4) ** 2 ? RED : GREEN);
  const manifest = {
    format: "fluxtuber-avatar", format_version: 1, name: "Green check",
    canvas: { width: SIDE, height: SIDE },
    avatar: { kind: "frames", idle: "images/idle.png", talk: "images/idle.png" },
  };
  return ftZipStored([
    { name: "fluxtuber.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) },
    { name: "images/idle.png", bytes: picture },
  ]);
}

// Alpha of the overlay's visible avatar picture at a corner and at the centre.
function overlayAlpha(page) {
  return page.evaluate(() => {
    const img = [...document.querySelectorAll("#stage .avatar img")]
      .find((i) => getComputedStyle(i).display !== "none" && i.complete && i.naturalWidth);
    if (!img) return null;
    const c = document.createElement("canvas");
    c.width = img.naturalWidth;
    c.height = img.naturalHeight;
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    const at = (x, y) => g.getImageData(x, y, 1, 1).data[3];
    return { corner: at(1, 1), centre: at(c.width >> 1, c.height >> 1) };
  });
}

async function main() {
  const { id } = await api("POST", "/api/avatars", greenAvatar(), "application/x-fluxtuber");
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Chroma", avatar: id, visible: true });
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext();
  const problems = [];
  try {
    const control = await context.newPage();
    control.on("pageerror", (e) => problems.push(`control page error: ${e.message}`));
    await control.goto(`${server}/`);
    const row = control.locator("#avatars li", { hasText: "Green check" });
    await row.locator("button").first().click();
    const panel = control.locator(".chroma-panel");
    await panel.waitFor();
    const before = panel.locator("canvas.pick");
    await control.waitForFunction(() => document.querySelector(".chroma-panel canvas.pick").width > 0);
    await before.click({ position: { x: 2, y: 2 } });
    assert.strictEqual(await panel.locator('input[type="color"]').inputValue(), "#00ff00", "the picked colour");
    await control.waitForTimeout(200);
    const preview = await control.evaluate(() => {
      const c = document.querySelector(".chroma-panel canvas.checker");
      const g = c.getContext("2d");
      return { corner: g.getImageData(1, 1, 1, 1).data[3], centre: g.getImageData(c.width >> 1, c.height >> 1, 1, 1).data[3] };
    });
    assert.deepStrictEqual(preview, { corner: 0, centre: 255 }, "the preview shows the key");
    await panel.locator("button.primary").click();
    await panel.locator('[role="status"]').filter({ hasText: /\S/ }).waitFor();
    const saved = (await api("GET", "/api/avatars")).find((a) => a.id === id);
    assert.strictEqual(saved.chroma_key && saved.chroma_key.color, "#00ff00", "the key is saved");

    const overlay = await context.newPage();
    overlay.on("pageerror", (e) => problems.push(`overlay page error: ${e.message}`));
    await overlay.goto(`${server}/overlay`);
    await overlay.waitForFunction(() => document.querySelectorAll("#stage .avatar img").length > 0);
    await overlay.waitForTimeout(800);
    assert.deepStrictEqual(await overlayAlpha(overlay), { corner: 0, centre: 255 }, "the overlay draws the key");
    assert.deepStrictEqual(problems, [], "the pages reported errors");
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
  console.log("background removal in the browser: all checks passed");
}

main().catch((e) => { console.error(e); process.exit(1); });
