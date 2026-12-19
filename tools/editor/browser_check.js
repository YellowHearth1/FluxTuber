// Opens the real editor page in a real Chromium and builds two avatars through it, as a person
// would: choose pictures, switch to layers, press "talk", save to the library and download.
// Needs Playwright and a running FluxTuber. It is not part of check.sh because most machines
// have no browser for Playwright; run it by hand after changing the editor.
//
// Usage: node tools/editor/browser_check.js <server address> [Chromium DevTools address]
//   node tools/editor/browser_check.js http://127.0.0.1:7878
//   node tools/editor/browser_check.js http://127.0.0.1:7878 http://127.0.0.1:9222
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");
const { png } = require("./test_png.js");

const server = process.argv[2];
const devtools = process.argv[3];
if (!server) {
  console.error("usage: node tools/editor/browser_check.js <server address> [DevTools address]");
  process.exit(2);
}

const file = (name, size, rgba) => ({ name, mimeType: "image/png", buffer: Buffer.from(png(size, size, rgba)) });

async function avatarNames() {
  const r = await fetch(`${server}/api/avatars`);
  assert.strictEqual(r.status, 200);
  const body = await r.json();
  return (body.avatars || body).map((a) => a.name);
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext({ acceptDownloads: true });
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });

  await page.goto(`${server}/editor`);
  await page.selectOption("#lang", "uk");
  assert.match(await page.textContent("h1"), /Редактор/);

  // Two whole pictures, saved to the library.
  await page.fill("#ed-name", "Сирник з браузера");
  await page.selectOption("#ed-canvas", "720");
  const frameInputs = page.locator("#ed-frames input[type=file]");
  await frameInputs.nth(0).setInputFiles(file("idle.png", 720, [255, 200, 0, 255]));
  await page.locator("#ed-frames input[type=file]").nth(1).setInputFiles(file("talk.png", 720, [255, 120, 0, 255]));
  await page.waitForFunction(() => document.querySelectorAll("#ed-frames img.thumb").length === 2);
  assert.strictEqual(await page.locator("#ed-avatar img").count(), 1, "the preview shows one picture");
  await page.click("#ed-save");
  await page.waitForFunction(() => /Збережено/.test(document.getElementById("ed-status").textContent));
  assert.strictEqual(await page.textContent("#error"), "", "no error after saving frames");
  assert.ok((await avatarNames()).includes("Сирник з браузера"), "the library lists the frames avatar");

  // Layers, with roles guessed from the file names, a wrong-size warning and a download.
  await page.fill("#ed-name", "Лис з браузера");
  await page.check("input[name=ed-kind][value=rig]");
  assert.ok(await page.isVisible("#ed-layers-section"));
  await page.setInputFiles("#ed-add-layers", [
    file("body.png", 720, [200, 90, 30, 255]),
    file("mouth open.png", 720, [120, 0, 0, 255]),
    file("mouth closed.png", 720, [60, 0, 0, 255]),
    file("eyes closed.png", 360, [0, 0, 0, 255]),
  ]);
  await page.waitForFunction(() => document.querySelectorAll("#ed-layers li").length === 4);
  const roles = await page.$$eval("#ed-layers li select", (s) => s.map((x) => x.value));
  assert.deepStrictEqual([...roles].sort(), ["always", "eyes_closed", "mouth_closed", "mouth_open"]);

  const shown = () => page.$$eval("#ed-avatar img", (imgs) => imgs.length);
  const silent = await shown();
  await page.dispatchEvent("#ed-talk", "pointerdown");
  const talking = await shown();
  await page.dispatchEvent("#ed-talk", "pointerup");
  assert.strictEqual(silent, talking, "talking swaps the mouth, it does not add a layer");
  const mouths = await page.$$eval("#ed-avatar img", (imgs) => imgs.map((i) => i.src));
  assert.ok(mouths.length >= 2);

  const [download] = await Promise.all([page.waitForEvent("download"), page.click("#ed-download")]);
  assert.match(download.suggestedFilename(), /\.fluxtuber$/);
  const warnings = await page.textContent("#ed-warnings");
  assert.match(warnings, /360×360/, "the wrong-size layer is reported");
  await page.click("#ed-save");
  await page.waitForFunction(() => /Збережено/.test(document.getElementById("ed-status").textContent));
  assert.ok((await avatarNames()).includes("Лис з браузера"), "the library lists the rig avatar");

  // An error a person can read, not a code.
  await page.fill("#ed-name", "");
  await page.click("#ed-save");
  assert.match(await page.textContent("#error"), /назву/);
  assert.strictEqual(await page.textContent("#ed-status"), "", "an old saved line does not stay beside an error");

  assert.deepStrictEqual(problems, [], "the page reported errors");
  if (process.env.FT_SCREENSHOT) {
    await page.setViewportSize({ width: 900, height: 2400 });
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: process.env.FT_SCREENSHOT });
    await page.setViewportSize({ width: 390, height: 2400 });
    await page.screenshot({ path: process.env.FT_SCREENSHOT.replace(/\.png$/, "-phone.png") });
  }
  await browser.close();
  console.log("editor in the browser: all checks passed");
}

main().catch((e) => { console.error(e); process.exit(1); });
