// Plays every effect the server knows on one person and watches the overlay in a real
// Chromium every 100 ms: each effect must move the avatar, show something on it or change
// what it wears, leave nothing behind when it ends, and raise no page errors. Not part of
// check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber whose list has the person given, on stream. With FT_SHOTS set to
// a folder, it also saves a picture of each effect half-way through. Usage:
//   node tools/browser/effects_check.js <server address> <Fluxer ID> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");

const [server, person, devtools] = process.argv.slice(2);
if (!server || !person) {
  console.error("usage: node tools/browser/effects_check.js <server address> <Fluxer ID> [DevTools address]");
  process.exit(2);
}
const LONGEST_MS = 15000;

async function api(method, route, body) {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// One look at the avatar: its motion, the effect pieces on it, and its visible pictures.
function look(page) {
  return page.$eval("#stage .avatar", (a) => ({
    transform: getComputedStyle(a).transform + getComputedStyle(a.querySelector(".canvas")).transform,
    pieces: a.querySelectorAll(".fx, .fx-text, .fx-viewer").length,
    pictures: [...a.querySelectorAll(".canvas img")]
      .filter((img) => getComputedStyle(img).display !== "none")
      .map((img) => img.src)
      .join(" "),
  }));
}

async function main() {
  const effects = await api("GET", "/api/effects");
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(`${server}/overlay`);
  await page.waitForSelector("#stage .avatar img");
  await page.waitForTimeout(800);
  const rest = await look(page);
  const report = [];

  for (const effect of effects) {
    await api("POST", "/api/effects", { effect: effect.id, fluxer_user_id: person, force: "hit" });
    const started = Date.now();
    let changed = false;
    let lastChange = started;
    let shot = !process.env.FT_SHOTS;
    while (Date.now() - started < LONGEST_MS) {
      await page.waitForTimeout(100);
      const now = await look(page);
      const busy = now.transform !== rest.transform || now.pieces > 0 || now.pictures !== rest.pictures;
      if (busy) {
        changed = true;
        lastChange = Date.now();
        if (!shot && Date.now() - started > 300) {
          await page.screenshot({ path: path.join(process.env.FT_SHOTS, `${effect.id}.png`) });
          shot = true;
        }
      } else if (changed && Date.now() - lastChange > 600) {
        break;
      }
    }
    const end = await look(page);
    const ms = lastChange - started;
    assert.ok(changed, `${effect.id}: nothing showed on the avatar`);
    assert.strictEqual(end.pieces, 0, `${effect.id}: pieces left behind`);
    assert.strictEqual(end.transform, rest.transform, `${effect.id}: the avatar did not come back`);
    assert.strictEqual(end.pictures, rest.pictures, `${effect.id}: the avatar still wears something`);
    report.push(`${effect.id} ${(ms / 1000).toFixed(1)} s`);
  }
  assert.deepStrictEqual(problems, [], "the overlay reported errors");
  await browser.close();
  console.log(`effects in the browser: all checks passed (${report.join(", ")})`);
}

main().catch((e) => { console.error(e); process.exit(1); });
