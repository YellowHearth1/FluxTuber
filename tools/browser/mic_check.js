// Checks the microphone page in a real Chromium started with a fake microphone
// (--use-fake-ui-for-media-stream --use-fake-device-for-media-stream), which beeps about once a
// second: the chosen person must start and stop talking on the server with the beeps, the
// level bar must move, and stopping or closing the tab must leave them quiet. Not part of check.sh, for the same
// reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one person (Fluxer ID 990031)
// and takes them off the list again at the end. Usage:
//   node tools/browser/mic_check.js <server address> <DevTools address of that Chromium>
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");

const [server, devtools] = process.argv.slice(2);
if (!server || !devtools) {
  console.error("usage: node tools/browser/mic_check.js <server address> <DevTools address>");
  process.exit(2);
}
const PERSON = "990031";

async function api(method, route, body) {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

const talkingNow = async () => (await api("GET", "/api/state")).speaking.includes(PERSON);

async function main() {
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Mic", avatar: "example-rig", visible: true });
  const browser = await chromium.connectOverCDP(devtools);
  const context = await browser.newContext({ permissions: ["microphone"] });
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    await page.goto(`${server}/mic`);
    await page.selectOption("#mic-who", PERSON);
    await page.fill("#mic-threshold", "40");
    await page.click("#mic-start");
    await page.waitForSelector("#mic-stop:not([hidden])");
    // Read the server every 100 ms for four seconds: the beeps turn talking on and off.
    const seen = [];
    let widest = 0;
    for (let i = 0; i < 40; i++) {
      seen.push(await talkingNow());
      widest = Math.max(widest, parseFloat(await page.$eval("#mic-bar", (b) => b.style.width) || "0"));
      await page.waitForTimeout(100);
    }
    const changes = seen.filter((v, i) => i > 0 && v !== seen[i - 1]).length;
    assert.ok(seen.includes(true) && seen.includes(false), `talking and quiet both seen: ${seen.join("")}`);
    assert.ok(changes >= 2, `talking follows the beeps: ${changes} changes`);
    assert.ok(widest > 40, `the level bar moves: ${widest} %`);
    await page.click("#mic-stop");
    await page.waitForTimeout(300);
    assert.strictEqual(await talkingNow(), false, "stopping leaves the person quiet");
    // Closing the tab while talking must not leave the avatar talking.
    await page.click("#mic-start");
    for (let i = 0; i < 40 && !(await talkingNow()); i++) await page.waitForTimeout(50);
    assert.ok(await talkingNow(), "talking again before the tab closes");
    await page.close({ runBeforeUnload: true });
    await new Promise((done) => setTimeout(done, 500));
    assert.strictEqual(await talkingNow(), false, "closing the tab leaves the person quiet");
    assert.deepStrictEqual(problems, [], "the page reported errors");
    console.log(`microphone page in the browser: all checks passed (${changes} changes, bar up to ${widest} %)`);
  } finally {
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
