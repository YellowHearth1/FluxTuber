// Checks the guest's own microphone on the guest page in a real Chromium that plays a made-up
// voice as its microphone: the page sends "talking" with a loudness step, then "quiet", and a
// muted microphone sends a mute and no talking. Only those frames leave the page: the check
// stands in for the streamer's server at the page's socket and looks at every frame.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a FluxTuber started as for guest_check.js, and a Chromium with a fake microphone that
// plays a voice in a loop, as for vowel_mic_check.js. Usage:
//   node tools/browser/guest_mic_check.js http://127.0.0.1:7997 http://localhost:7996 <DevTools address>
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const door_ = require(path.join(__dirname, "guest_door.js"));

const [server, door, devtools] = process.argv.slice(2);
if (!server || !door || !devtools) {
  console.error("usage: node tools/browser/guest_mic_check.js <server> <public door> <DevTools address>");
  process.exit(2);
}
const api = door_.api(server);

(async () => {
  const fluxer = await door_.setUp(api, door);
  const browser = await chromium.connectOverCDP(devtools);
  const context = await browser.newContext({ locale: "en-US" });
  await context.grantPermissions(["microphone"], { origin: door });
  const page = await context.newPage();
  const frames = [];
  try {
    await door_.viaCaddy(page, context, door);
    // The page's socket to the streamer, replaced by one that keeps every frame: a browser can
    // not send the https Origin a page behind Caddy sends, so the real socket would refuse it.
    await page.exposeFunction("ftFrame", (text) => frames.push({ ...JSON.parse(text), at: Date.now() }));
    await page.addInitScript(() => {
      window.WebSocket = class {
        constructor(url) {
          this.url = url;
          this.readyState = 0;
          setTimeout(() => {
            this.readyState = 1;
            if (this.onopen) this.onopen();
            if (this.onmessage) this.onmessage({ data: JSON.stringify({ t: "status", standing: "member" }) });
          }, 50);
        }
        send(text) { window.ftFrame(text); }
        close() { this.readyState = 3; }
      };
      window.WebSocket.OPEN = 1;
    });
    await door_.signIn(page, api, door);
    assert.ok(!(await page.$eval("#guest-mic", (el) => el.hidden)), "members see the microphone");

    await page.click("#guest-mic-start");
    await page.waitForFunction(() => /listening/.test(document.getElementById("guest-mic-status").textContent));
    const until = async (test, what) => {
      for (let i = 0; i < 100; i++) {
        if (frames.some(test)) return;
        await page.waitForTimeout(100);
      }
      assert.fail(`no ${what} in ${JSON.stringify(frames.slice(-10))}`);
    };
    await until((f) => f.t === "sp" && f.on && f.lv > 0, "talking with a loudness");
    await until((f) => f.t === "sp" && !f.on, "falling quiet");
    // While talking, the page says so again at least every second: the room takes 2 s of
    // silence as gone quiet.
    await page.waitForTimeout(3000);
    let since = null;
    let longest = 0;
    for (const f of frames.filter((f) => f.t === "sp")) {
      if (since !== null) {
        assert.ok(f.at - since <= 1500, `a gap of ${f.at - since} ms while talking`);
        longest = Math.max(longest, f.at - since);
      }
      since = f.on ? f.at : null;
    }
    // Nothing but these three kinds of frame, with nothing else in them.
    const shapes = { sp: ["lv", "on", "t"], mute: ["on", "t"], ping: ["t"] };
    for (const f of frames) {
      const { at: _, ...sent } = f;
      assert.deepStrictEqual(Object.keys(sent).sort(), shapes[f.t], JSON.stringify(sent));
      if (f.t === "sp") assert.ok(Number.isInteger(f.lv) && f.lv >= 0 && f.lv <= 15, JSON.stringify(f));
    }

    await page.click("#guest-mic-mute");
    await until((f) => f.t === "mute" && f.on, "a mute");
    const muted = frames.length;
    await page.waitForTimeout(1500);
    assert.ok(!frames.slice(muted).some((f) => f.t === "sp" && f.on), "no talking while muted");

    await page.click("#guest-mic-stop");
    assert.ok(await page.$eval("#guest-mic-stop", (el) => el.hidden));
    console.log(`guest microphone: ok (${frames.length} frames, longest gap while talking ${longest} ms)`);
  } finally {
    await context.close();
    await browser.close();
    fluxer.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
