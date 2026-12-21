// Switches an avatar's expression and toggles through the local API and checks, in a real
// Chromium, that the overlay shows the right pictures: the same rules as expressions.js and
// crates/fluxtuber-format/src/expression.rs. Not part of check.sh, for the same reason as
// pages_check.js.
//
// Needs a running FluxTuber whose list has the person given, wearing a rig avatar with at
// least one expression that hides a part, or one toggle. Usage:
//   node tools/browser/moods_check.js <server address> <Fluxer ID> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");

const [server, person, devtools] = process.argv.slice(2);
if (!server || !person) {
  console.error("usage: node tools/browser/moods_check.js <server address> <Fluxer ID> [DevTools address]");
  process.exit(2);
}

async function api(method, path, body) {
  const reply = await fetch(`${server}${path}`, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!reply.ok) assert.fail(`${method} ${path}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// No expression, and every toggle as the file starts it. A toggle in a group takes the others
// off, so the ones that start off are set first.
async function asDrawn(avatar) {
  await api("PUT", `/api/people/${person}/expression`, { expression: null });
  for (const t of [...avatar.toggles].sort((a, b) => a.on - b.on)) {
    await api("POST", `/api/people/${person}/toggles/${t.name}`, { on: t.on });
  }
}

// How many pictures of the person's avatar are visible now.
function visible(page) {
  return page.$eval("#stage .avatar", (a) => [...a.querySelectorAll("img")].filter((img) => {
    const style = getComputedStyle(img);
    return style.display !== "none" && style.visibility !== "hidden" && Number(style.opacity) > 0;
  }).length);
}

async function main() {
  const state = await api("GET", "/api/state");
  const me = state.participants.find((p) => p.fluxer_user_id === person);
  assert.ok(me, `${person} is on the list`);
  const avatars = await api("GET", "/api/avatars");
  const avatar = avatars.find((a) => a.id === me.avatar);
  assert.ok(avatar.expressions.length || avatar.toggles.length, "the avatar has moods");
  await asDrawn(avatar);

  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  page.on("console", (m) => { if (m.type() === "error") problems.push(`console: ${m.text()}`); });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(`${server}/overlay`);
  await page.waitForSelector("#stage .avatar img");
  await page.waitForTimeout(500);
  const drawn = await visible(page);
  const seen = [`as drawn: ${drawn}`];

  for (const e of avatar.expressions) {
    await api("PUT", `/api/people/${person}/expression`, { expression: e.name });
    await page.waitForTimeout(400);
    seen.push(`${e.name}: ${await visible(page)}`);
  }
  await api("PUT", `/api/people/${person}/expression`, { expression: null });
  await page.waitForTimeout(400);
  assert.strictEqual(await visible(page), drawn, "back to as drawn");

  for (const t of avatar.toggles) {
    const mood = await api("POST", `/api/people/${person}/toggles/${t.name}`, {});
    await page.waitForTimeout(400);
    seen.push(`${t.name} ${mood.toggles.includes(t.name) ? "on" : "off"}: ${await visible(page)}`);
    await api("POST", `/api/people/${person}/toggles/${t.name}`, {});
  }
  await asDrawn(avatar);
  await page.waitForTimeout(400);
  assert.strictEqual(await visible(page), drawn, "toggles back as they were");
  assert.ok(new Set(seen.map((s) => s.split(": ")[1])).size > 1, `some mood changes the picture: ${seen}`);
  assert.deepStrictEqual(problems, [], "the overlay reported errors");
  if (process.env.FT_SCREENSHOT) await page.screenshot({ path: process.env.FT_SCREENSHOT });
  await browser.close();
  console.log(`moods in the browser: all checks passed (${seen.join(", ")})`);
}

main().catch((e) => { console.error(e); process.exit(1); });
