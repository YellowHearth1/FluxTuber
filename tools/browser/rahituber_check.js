// Checks an imported RahiTuber layer set in a real Chromium: a state that puts on a hidden,
// tinted hat becomes a toggle, a tag state becomes an expression that takes the arm away, the
// arm's two-frame sprite sheet shows one frame at a time, and the breathing head moves. Not part
// of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it imports one avatar and adds one person
// (Fluxer ID 990038), and takes the person off the list again at the end. Usage:
//   node tools/browser/rahituber_check.js <server address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");
const { ftZipStored } = require(path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "zip.js"));

const [server, devtools] = process.argv.slice(2);
if (!server) {
  console.error("usage: node tools/browser/rahituber_check.js <server address> [DevTools address]");
  process.exit(2);
}
const PERSON = "990038";
const FIXTURES = path.join(__dirname, "..", "..", "crates", "fluxtuber-import", "tests", "fixtures", "rahi_basic");

const LAYERS = `<Config>
  <layers>
    <layer id="hat" name="Hat" visible="0" posY="-40"><IdleSprite path="Hat.PNG"><tint r="0" g="1" b="0" a="1"/></IdleSprite></layer>
    <layer id="head" name="Head" breathing="1" breathTime="2"><IdleSprite path="head_idle.png"/></layer>
    <layer id="arm" name="Arm" posX="40"><TagList><Tag visible="1">limbs</Tag></TagList>
      <IdleSprite path="arm.png"><anim gridX="2" gridY="1" fps="4" fCount="2"/></IdleSprite></layer>
  </layers>
  <hotkeys>
    <hotkey name="Hat"><state id="hat" state="1"/></hotkey>
    <hotkey name="No arms"><tagState tagId="limbs" state="0"/></hotkey>
  </hotkeys>
</Config>`;

function bundle() {
  const pictures = ["Hat.PNG", "head_idle.png", "arm.png"].map((name) => ({ name, bytes: fs.readFileSync(path.join(FIXTURES, name)) }));
  return ftZipStored([{ name: "layers.xml", bytes: new TextEncoder().encode(LAYERS) }, ...pictures]);
}

async function api(method, route, body, type = "application/json") {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": type },
    body: body === undefined ? undefined : type === "application/json" ? JSON.stringify(body) : body,
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

// Each picture of the avatar by its width: whether it shows and its filter.
async function pictures(page) {
  return page.$$eval("#stage .avatar img", (imgs) =>
    imgs.map((i) => ({ width: i.naturalWidth, shown: i.style.display !== "none", filter: i.style.filter || "" })));
}

async function main() {
  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    const imported = await api("POST", "/api/import?name=Rahi", bundle(), "application/x-fluxtuber-import");
    assert.deepStrictEqual(imported.warnings, [], "nothing left behind");
    await api("PUT", `/api/participants/${PERSON}`, { display_name: "Rahi", avatar: imported.id, visible: true });
    await page.goto(`${server}/overlay?only=${PERSON}`);
    await page.waitForFunction(() => [...document.querySelectorAll("#stage .avatar img")].every((i) => i.complete && i.naturalWidth > 0));
    await page.waitForTimeout(300);
    const [arm, head, hat] = await pictures(page);
    assert.strictEqual(arm.width, 6, "one frame of the arm's two-frame sheet");
    assert.ok(arm.shown && head.shown && !hat.shown, "the hat waits for its state");
    assert.match(hat.filter, /ft-tint-00ff00/, "the hat keeps its green tint");

    await api("POST", `/api/people/${PERSON}/toggles/hat`, { on: true });
    await page.waitForTimeout(500);
    assert.ok((await pictures(page))[2].shown, "the Hat state is a toggle");
    await api("PUT", `/api/people/${PERSON}/expression`, { expression: "no-arms" });
    await page.waitForTimeout(500);
    const after = await pictures(page);
    assert.ok(!after[0].shown && after[2].shown, "No arms takes the arm away and the hat stays on");

    const transform = () => page.$$eval("#stage .avatar img", (imgs) => imgs[1].style.transform);
    const before = await transform();
    await page.waitForTimeout(500);
    assert.notStrictEqual(await transform(), before, "the head breathes");
    assert.deepStrictEqual(problems, [], "the overlay reported errors");
    console.log("RahiTuber import in the browser: all checks passed");
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
