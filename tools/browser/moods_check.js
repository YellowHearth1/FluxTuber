// Switches an avatar's expression and toggles through the local API and the control page and
// checks, in a real Chromium, that the overlay shows the right pictures and the control page
// follows: the same rules as expressions.js and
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

// How many pictures of the person's avatar are visible now, counted between blinks: a blink
// swaps the open eyes for the closed ones, and when a toggle hides the closed ones (as in the
// test avatar, where "shades" shows them) the count would drop by one for a moment.
async function visible(page) {
  await page.waitForFunction(() => [...shown.values()].every((v) =>
    performance.now() >= v.blinkUntil && v.nextBlinkAt - performance.now() > 150));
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

  // One button round the expressions shows the same pictures as switching them one by one,
  // and comes back to as drawn; one button round a group shows each of its toggles in turn.
  for (let i = 0; i <= avatar.expressions.length; i++) {
    const mood = await api("POST", `/api/people/${person}/expression/next`, {});
    await page.waitForTimeout(400);
    const name = mood.expression || "as drawn";
    const expected = i < avatar.expressions.length ? seen[i + 1] : seen[0];
    assert.strictEqual(`${name}: ${await visible(page)}`, expected, `one button, step ${i + 1}`);
  }
  const groups = [...new Set(avatar.toggles.map((t) => t.group).filter(Boolean))];
  for (const g of groups) {
    const members = avatar.toggles.filter((t) => t.group === g).map((t) => t.name);
    // From none of them on, whatever the file starts with.
    for (const m of members) await api("POST", `/api/people/${person}/toggles/${m}`, { on: false });
    const steps = [];
    for (let i = 0; i <= members.length; i++) {
      const mood = await api("POST", `/api/people/${person}/groups/${g}/next`, {});
      steps.push(members.filter((m) => mood.toggles.includes(m)).join("+") || "none");
    }
    assert.deepStrictEqual(steps, [...members, "none"], `one button round the group ${g}`);
    seen.push(`round ${g}: ${steps.join(" > ")}`);
  }
  await asDrawn(avatar);
  await page.waitForTimeout(400);
  assert.strictEqual(await visible(page), drawn, "as drawn after the rounds");

  // The control page switches the same moods and follows changes made elsewhere.
  const control = await page.context().newPage();
  control.on("pageerror", (e) => problems.push(`control page error: ${e.message}`));
  await control.goto(`${server}/`);
  const row = control.locator(`.participant[data-id="${person}"]`);
  await row.locator(".moods").waitFor();
  if (avatar.expressions.length) {
    const first = avatar.expressions[0];
    await row.locator(".moods select").selectOption(first.name);
    await page.waitForTimeout(400);
    assert.strictEqual(`${first.name}: ${await visible(page)}`, seen[1], "the control page sets the expression");
    await api("PUT", `/api/people/${person}/expression`, { expression: null });
    await control.waitForFunction((id) =>
      document.querySelector(`.participant[data-id="${id}"] .moods select`).value === "", person);
  }
  for (const t of avatar.toggles) {
    const box = row.locator(".moods label", { hasText: t.label || t.name }).locator("input");
    await box.click();
    await page.waitForTimeout(300);
    const now = await api("GET", "/api/moods");
    assert.strictEqual(now[person].toggles.includes(t.name), !t.on, `the control page flips ${t.name}`);
    await asDrawn(avatar);
    await control.waitForFunction(([id, name, on]) =>
      [...document.querySelectorAll(`.participant[data-id="${id}"] .moods label`)]
        .find((l) => l.textContent.trim() === name).querySelector("input").checked === on,
    [person, t.label || t.name, t.on]);
  }
  await page.waitForTimeout(400);
  assert.strictEqual(await visible(page), drawn, "back as drawn after the control page");
  assert.deepStrictEqual(problems, [], "the overlay reported errors");
  if (process.env.FT_SCREENSHOT) await page.screenshot({ path: process.env.FT_SCREENSHOT });
  await browser.close();
  console.log(`moods in the browser: all checks passed (${seen.join(", ")})`);
}

main().catch((e) => { console.error(e); process.exit(1); });
