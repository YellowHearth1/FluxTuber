// Checks the whole way from a Fluxer voice channel to the avatar: FluxTuber's bot joins the
// channel of the person it follows, the overlay page (opened with ?voice=<key>, as in OBS)
// listens there, and the server's event stream must then say that the person speaks, which
// vowels they make and how loud they are, and that they stop when they leave.
// Not part of check.sh: it needs a LiveKit server and a pretend Fluxer.
//
// Needs:
// - a LiveKit server in development mode, as in tools/browser/voice_vowels_check.js;
// - the pretend Fluxer: `python3 -I tools/browser/fake_fluxer_voice.py 7981 <LiveKit ws address> 1041`;
// - a FluxTuber with no Fluxer settings yet, e.g. `fluxtuber --listen 127.0.0.1:7990 --data-dir <new folder>`.
// Usage:
//   node tools/browser/fluxer_voice_check.js <FluxTuber address> <LiveKit ws address> <pretend Fluxer address> [DevTools]
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");
const { openPage, speak } = require("./livekit_voice.js");

const [server, liveKit, fluxer] = process.argv.slice(2);
const devtools = process.argv[5] || "http://127.0.0.1:9222";
const FOLLOWED = "1041";
if (!server || !liveKit || !fluxer) {
  console.error("usage: fluxer_voice_check.js <FluxTuber address> <LiveKit ws address> <pretend Fluxer address> [DevTools]");
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function put(path, body) {
  const answer = await fetch(`${server}${path}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  assert.ok(answer.ok, `PUT ${path}: ${answer.status}`);
}

// The bot signs in after FluxTuber's next try to reach Fluxer, which can take half a minute.
async function botInVoice() {
  for (let i = 0; i < 90; i++) {
    const state = await (await fetch(`${server}/api/fluxer`)).json();
    if (state.bot && state.bot.joined && state.voice_key) return state.voice_key;
    await sleep(1000);
  }
  throw new Error("the bot did not join the voice channel");
}

(async () => {
  await put("/api/fluxer/address", { instance: fluxer });
  await put("/api/fluxer/follow", { fluxer_user_id: FOLLOWED });
  await put("/api/fluxer/token", { token: "pretend-bot-token" });
  const key = await botInVoice();

  const events = [];
  const stream = new WebSocket(`${server.replace(/^http/, "ws")}/ws`);
  stream.onmessage = (m) => {
    const e = JSON.parse(String(m.data));
    if (["speaking", "vowel", "level"].includes(e.t) && e.fluxer_user_id === FOLLOWED) events.push({ ...e, at: Date.now() });
  };

  const browser = await chromium.connectOverCDP(devtools);
  const ctx = browser.contexts()[0] || (await browser.newContext());
  const errors = [];
  const overlay = await ctx.newPage();
  overlay.on("pageerror", (e) => errors.push(String(e)));
  await overlay.goto(`${server}/overlay?voice=${encodeURIComponent(key)}`);
  await overlay.mouse.click(5, 5);
  const speaker = await openPage(ctx, server, "/overlay", errors);
  try {
    await sleep(3000);
    await speak(speaker, liveKit, `user_${FOLLOWED}_1`);
    await sleep(9000);
    const leftAt = Date.now();
    await speaker.evaluate(() => window.room.disconnect());
    await sleep(4000);

    const speaking = events.filter((e) => e.t === "speaking");
    const vowels = new Set(events.filter((e) => e.t === "vowel").map((e) => e.vowel));
    const loudest = Math.max(0, ...events.filter((e) => e.t === "level").map((e) => e.level));
    console.log(`speaking: ${speaking.map((e) => e.speaking).join(" ")}; vowels: ${[...vowels].join(" ")}; loudest ${loudest}`);
    assert.ok(speaking.length > 0 && speaking[0].speaking, "the person should start speaking");
    assert.ok(vowels.has("a") && vowels.has("i"), "both vowels should reach the event stream");
    assert.ok(loudest > 0.4, `the voice should be heard loud: ${loudest}`);
    const last = speaking[speaking.length - 1];
    assert.strictEqual(last.speaking, false, "the person should stop speaking after leaving");
    assert.ok(last.at - leftAt < 2000, "the stop should come at once");
    assert.deepStrictEqual(errors, []);
    console.log("ok   a Fluxer voice channel reaches the avatar: speaking, vowels, loudness and leaving");
  } finally {
    await speaker.evaluate(() => window.room && window.room.disconnect()).catch(() => {});
    await speaker.close();
    await overlay.close();
    await browser.close();
    stream.close();
  }
})().catch((e) => {
  console.error(`FAIL ${e.message}`);
  process.exitCode = 1;
});
