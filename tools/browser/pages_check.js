// Opens the control page and the OBS overlay in a real Chromium, as a streamer would: press
// "Add example", open the overlay, hold the test button and check that the avatars change.
// Needs Playwright and a running FluxTuber with an empty data folder. Not part of check.sh,
// because most machines have no browser for Playwright; run it by hand after changing the pages.
//
// Usage: node tools/browser/pages_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");

const server = process.argv[2];
const devtools = process.argv[3];
if (!server) {
  console.error("usage: node tools/browser/pages_check.js <server address> [DevTools address]");
  process.exit(2);
}

function watchProblems(page, label, problems) {
  page.on("pageerror", (e) => problems.push(`${label} page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`${label} console: ${m.text()}`); });
}

// What the overlay shows right now: for every avatar, which pictures are visible.
function overlayLook(page) {
  return page.$$eval("#stage .avatar", (avatars) => avatars.map((a) =>
    [...a.querySelectorAll("img")].map((img) => {
      const style = getComputedStyle(img);
      return style.display !== "none" && style.visibility !== "hidden" && Number(style.opacity) > 0;
    }).join("")));
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext();
  const problems = [];
  const control = await context.newPage();
  watchProblems(control, "control", problems);
  await control.goto(`${server}/`);
  await control.selectOption("#lang", "uk");
  // The OBS link carries the voice key so the overlay can listen to Fluxer voice.
  await control.waitForFunction(() => document.querySelector("#obs-url").value.includes("?voice="));
  assert.match(await control.inputValue("#obs-url"), new RegExp(`^${server}/overlay\\?voice=[0-9a-f]{32}$`));
  assert.ok(await control.isVisible("#empty"), "a fresh data folder shows the empty hint");

  await control.click("#add-example");
  await control.waitForFunction(() => document.querySelectorAll("#people .participant").length > 0);
  const people = await control.locator("#people .participant").count();

  const overlay = await context.newPage();
  watchProblems(overlay, "overlay", problems);
  await overlay.setViewportSize({ width: 1920, height: 1080 });
  await overlay.goto(`${server}/overlay`);
  await overlay.waitForFunction((n) => document.querySelectorAll("#stage .avatar").length === n, people);
  await overlay.waitForTimeout(500);
  const silent = await overlayLook(overlay);

  const talk = control.getByRole("button", { name: "Тест: тримайте, ніби говорить" });
  for (let i = 0; i < people; i++) {
    await talk.nth(i).dispatchEvent("pointerdown");
  }
  await overlay.waitForTimeout(600);
  const talking = await overlayLook(overlay);
  for (let i = 0; i < people; i++) {
    assert.notStrictEqual(talking[i], silent[i], `avatar ${i + 1} changes when it talks`);
    await talk.nth(i).dispatchEvent("pointerup");
  }
  await overlay.waitForTimeout(600);

  // An effect from the rewards panel reaches the overlay without errors.
  await control.click("#rd-try");
  await control.waitForFunction(() => document.getElementById("rd-status").textContent.length > 0);
  await overlay.waitForTimeout(800);

  // The row of avatars can stand at the left or the right of the scene.
  for (const [align, side] of [["left", "left"], ["right", "right"]]) {
    await overlay.goto(`${server}/overlay?align=${align}`);
    await overlay.waitForSelector("#stage .avatar");
    const box = await overlay.$eval("#stage", (stage) => {
      const first = stage.firstElementChild.getBoundingClientRect();
      const last = stage.lastElementChild.getBoundingClientRect();
      return { left: first.left, right: innerWidth - last.right };
    });
    assert.ok(box[side] < 1, `align=${align} puts the avatars at the ${side}: ${JSON.stringify(box)}`);
  }
  // Names under the avatars only when the link asks for them.
  assert.strictEqual(await overlay.locator(".ft-name").count(), 0, "no names by default");
  await overlay.goto(`${server}/overlay?labels=1`);
  await overlay.waitForSelector("#stage .avatar");
  assert.strictEqual(await overlay.locator(".ft-name").count(), people, "labels=1 names everyone");

  // hide= leaves people out, for example the streamer on a scene for guests.
  const firstId = await control.locator("#people .participant").first().getAttribute("data-id");
  await overlay.goto(`${server}/overlay?hide=${encodeURIComponent(firstId)}`);
  await overlay.waitForTimeout(800);
  assert.strictEqual(await overlay.locator("#stage .avatar").count(), people - 1, "hide= leaves one out");

  // With fade=, talking cross-fades: half-way the pictures are part-way, at the end the same
  // as without it.
  await overlay.goto(`${server}/overlay?fade=400`);
  await overlay.waitForFunction((n) => document.querySelectorAll("#stage .avatar").length === n, people);
  await overlay.waitForTimeout(800);
  assert.deepStrictEqual(await overlayLook(overlay), silent, "fade: the same silent look");
  for (let i = 0; i < people; i++) await talk.nth(i).dispatchEvent("pointerdown");
  await overlay.waitForTimeout(150);
  const fading = await overlay.$$eval("#stage .avatar img", (imgs) =>
    imgs.map((img) => Number(getComputedStyle(img).opacity)).filter((o) => o > 0.02 && o < 0.98).length);
  assert.ok(fading > 0, "fade: pictures are part-way through the cross-fade");
  await overlay.waitForTimeout(800);
  assert.deepStrictEqual(await overlayLook(overlay), talking, "fade: the same talking look");
  for (let i = 0; i < people; i++) await talk.nth(i).dispatchEvent("pointerup");

  assert.deepStrictEqual(problems, [], "the pages reported errors");
  if (process.env.FT_SCREENSHOT) {
    await control.setViewportSize({ width: 900, height: 2000 });
    await control.screenshot({ path: process.env.FT_SCREENSHOT });
    await overlay.screenshot({ path: process.env.FT_SCREENSHOT.replace(/\.png$/, "-overlay.png") });
  }
  await browser.close();
  console.log(`control page and overlay in the browser: all checks passed (${people} example avatars)`);
}

main().catch((e) => { console.error(e); process.exit(1); });
