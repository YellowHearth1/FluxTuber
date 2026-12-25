// Checks the microphone page in a real Chromium started with a fake microphone
// (--use-fake-ui-for-media-stream --use-fake-device-for-media-stream), which beeps about once a
// second: the chosen person must start and stop talking on the server with the beeps, the
// level bar and the loudness the overlays get must move, and stopping, closing the tab or a
// crashed tab must leave them quiet. A page from another site must not get the microphone
// socket. Not part of check.sh, for the same reason as pages_check.js.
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
const micPages = async () => (await api("GET", "/api/state")).mic_pages;
const mutedNow = async () => (await api("GET", "/api/state")).presence.muted.includes(PERSON);

// Loudness the overlays are told about, in order.
const levels = [];
function listen() {
  const socket = new WebSocket(`${server.replace(/^http/, "ws")}/ws`);
  socket.onmessage = (msg) => {
    const ev = JSON.parse(msg.data);
    if (ev.t === "level" && ev.fluxer_user_id === PERSON) levels.push(ev.level);
  };
  return new Promise((done) => { socket.onopen = () => done(socket); });
}

async function waitTalking(page) {
  await page.click("#mic-start");
  for (let i = 0; i < 40 && !(await talkingNow()); i++) await page.waitForTimeout(50);
  assert.ok(await talkingNow(), "talking again");
}

async function main() {
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Mic", avatar: "example-rig", visible: true });
  const overlay = await listen();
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
    for (let i = 0; i < 20 && (await micPages()) !== 1; i++) await page.waitForTimeout(50);
    assert.strictEqual(await micPages(), 1, "the program sees the microphone page, so its start step ticks");
    const details = await page.textContent("#mic-details");
    assert.match(details, / Hz/, "the page says what the browser opened");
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
    const loudest = Math.max(...levels);
    assert.ok(levels.length >= 4 && loudest > 0.1, `the overlays get loudness: ${levels.length} updates, up to ${loudest}`);
    assert.ok(levels.every((l) => l >= 0 && l <= 1), "loudness stays between 0 and 1");
    // Switched off with the M key, the person shows as muted and never talks.
    await page.locator("body").press("m");
    await page.waitForTimeout(200);
    assert.ok(await mutedNow(), "M switches the microphone off and shows the person as muted");
    let talkedWhileMuted = false;
    for (let i = 0; i < 15; i++) {
      talkedWhileMuted ||= await talkingNow();
      await page.waitForTimeout(100);
    }
    assert.ok(!talkedWhileMuted, "a switched-off microphone does not talk");
    await page.click("#mic-mute");
    await page.waitForTimeout(200);
    assert.ok(!(await mutedNow()), "the button switches it on again");
    // A hotkey through the server switches it too.
    await api("POST", `/api/people/${PERSON}/mic`, { mute: "flip" });
    await page.waitForTimeout(200);
    assert.ok(await mutedNow(), "a hotkey switches the microphone off");
    await api("POST", `/api/people/${PERSON}/mic`, { mute: "off" });
    await page.waitForTimeout(200);
    assert.ok(!(await mutedNow()), "and on again");
    // Push-to-talk: nothing while the key is up, talking while a hotkey holds it, quiet at once
    // when it is let go.
    await page.check("#mic-ptt");
    const watch = async (ms) => {
      let talked = false;
      for (let t = 0; t < ms; t += 100) { talked ||= await talkingNow(); await page.waitForTimeout(100); }
      return talked;
    };
    assert.ok(!(await watch(1500)), "push-to-talk keeps quiet while the key is up");
    await api("POST", `/api/people/${PERSON}/mic`, { hold: true });
    assert.ok(await watch(2000), "held, the beeps make the person talk");
    await api("POST", `/api/people/${PERSON}/mic`, { hold: false });
    await page.waitForTimeout(150);
    assert.ok(!(await watch(1500)), "let go, the person is quiet at once");
    await page.uncheck("#mic-ptt");
    await page.click("#mic-stop");
    await page.waitForTimeout(300);
    assert.strictEqual(await talkingNow(), false, "stopping leaves the person quiet");
    assert.strictEqual(levels.at(-1), 0, "stopping sets the loudness back to 0");
    // Closing the tab while talking must not leave the avatar talking.
    await waitTalking(page);
    await page.close({ runBeforeUnload: true });
    await new Promise((done) => setTimeout(done, 500));
    assert.strictEqual(await talkingNow(), false, "closing the tab leaves the person quiet");
    // Nor must a tab that crashes, which says goodbye to nobody.
    const second = await context.newPage();
    second.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
    await second.goto(`${server}/mic`);
    await waitTalking(second);
    const cdp = await context.newCDPSession(second);
    cdp.send("Page.crash").catch(() => {});
    let quiet = false;
    for (let i = 0; i < 40 && !quiet; i++) {
      await new Promise((done) => setTimeout(done, 100));
      quiet = !(await talkingNow());
    }
    assert.ok(quiet, "a crashed tab leaves the person quiet");
    assert.strictEqual(await micPages(), 0, "and no microphone page is counted any more");
    assert.strictEqual(levels.at(-1), 0, "and their loudness at 0");
    // A page on another site must not get the microphone socket.
    const other = await context.newPage();
    const opened = await other.evaluate((url) => new Promise((done) => {
      const s = new WebSocket(url);
      s.onopen = () => done(true);
      s.onerror = () => done(false);
    }), `${server.replace(/^http/, "ws")}/api/mic`);
    assert.strictEqual(opened, false, "a page from elsewhere is refused");
    assert.deepStrictEqual(problems, [], "the page reported errors");
    console.log(`microphone page in the browser: all checks passed (${changes} changes, bar up to ${widest} %, ${levels.length} loudness updates up to ${loudest})`);
  } finally {
    overlay.close();
    await api("DELETE", `/api/participants/${PERSON}`);
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
