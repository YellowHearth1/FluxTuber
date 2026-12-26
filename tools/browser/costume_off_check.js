// Checks in a real Chromium that one avatar's costume comes off by itself on request: a colour
// costume worn "until I take it off" by two avatars, then `POST /api/people/{id}/costume/off`
// for one of them, which loses its colour while the other keeps it. Not part of check.sh, for
// the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder. Usage:
//   node tools/browser/costume_off_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/costume_off_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PEOPLE = ["990021", "990022"];

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

function colourCostume() {
  const manifest = {
    format: "fluxtuber-effect", format_version: 1, id: "check-colour",
    name: { uk: "Колір", en: "Colour" }, icon: "builtin:star", caption: false,
    stacking: { mode: "restart" }, params: [],
    layers: [{ kind: "costume", duration_ms: "until_stopped", source: { from: "filter", hue_deg: 120 },
      fallback: "skip", transition: { kind: "cut", ms: 0 } }],
  };
  return ftZipStored([{ name: "effect.json", bytes: new TextEncoder().encode(JSON.stringify(manifest)) }]);
}

(async () => {
  await api("POST", "/api/effects/import", colourCostume(), "application/x-fluxtuber-effect");
  for (const [i, id] of PEOPLE.entries()) {
    await api("PUT", `/api/participants/${id}`, { display_name: `Check ${i + 1}`, avatar: "example-frames", visible: true });
  }
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    await page.goto(`${server}/overlay?only=${PEOPLE.join(",")}&sound=0`);
    await page.waitForFunction(() => document.querySelectorAll("#stage .avatar").length === 2);
    const coloured = () => page.$$eval("#stage .avatar", (all) => all.map((a) =>
      [...a.querySelectorAll("*")].concat(a).some((el) => /hue-rotate/.test(el.style.filter || ""))));
    for (const id of PEOPLE) await api("POST", "/api/effects", { effect: "check-colour", fluxer_user_id: id });
    await page.waitForFunction(() => [...document.querySelectorAll("#stage .avatar")].every((a) =>
      [...a.querySelectorAll("*")].concat(a).some((el) => /hue-rotate/.test(el.style.filter || ""))), null, { timeout: 5000 });
    assert.deepStrictEqual(await coloured(), [true, true], "both wear the costume");
    const off = await api("POST", `/api/people/${PEOPLE[0]}/costume/off`, {});
    assert.strictEqual(off.worn, true, "the server knew the costume");
    await page.waitForTimeout(800);
    assert.deepStrictEqual(await coloured(), [false, true], "only the first one took it off");
    assert.deepStrictEqual(problems, []);
    console.log("one costume off: ok");
  } finally {
    for (const id of PEOPLE) await api("DELETE", `/api/participants/${id}`).catch(() => {});
    await context.close();
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
