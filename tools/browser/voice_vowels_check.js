// Checks that the overlay hears vowels and loudness in Fluxer voice (assets/voice-ears.js) the
// way it would in a real voice channel: one page publishes a made-up voice ("a" for three
// seconds, then "i") to a LiveKit server, and the overlay page subscribes to it and must hear
// both vowels and a loudness well above silence.
// Not part of check.sh: it needs a LiveKit server.
//
// Needs a running FluxTuber and a LiveKit server in development mode (`livekit-server --dev`,
// whose key is `devkey` and secret `secret`). Chromium does not try loopback addresses for
// WebRTC, so give LiveKit an address of the machine's network card, also as `--node-ip`.
// Usage:
//   node tools/browser/voice_vowels_check.js <FluxTuber address> <LiveKit ws address> [Chromium DevTools address]
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");
const { token, openPage, speak } = require("./livekit_voice.js");

const server = process.argv[2] || "http://127.0.0.1:7990";
const liveKit = process.argv[3];
const devtools = process.argv[4] || "http://127.0.0.1:9222";
if (!liveKit) {
  console.error("usage: voice_vowels_check.js <FluxTuber address> <LiveKit ws address> [DevTools]");
  process.exit(2);
}

(async () => {
  const browser = await chromium.connectOverCDP(devtools);
  const ctx = browser.contexts()[0] || (await browser.newContext());
  const errors = [];
  const listener = await openPage(ctx, server, "/overlay", errors);
  const speaker = await openPage(ctx, server, "/overlay", errors);
  try {
    await listener.evaluate(async ([url, t]) => {
      window.heard = [];
      window.levels = [];
      const LK = window.LivekitClient;
      const room = new LK.Room({ adaptiveStream: false, dynacast: false });
      room.on(LK.RoomEvent.TrackSubscribed, (track, _p, who) => {
        if (track.kind !== "audio") return;
        ftVoiceEars.listen(who.identity, track.mediaStreamTrack, (v) => window.heard.push(v), (l) => window.levels.push(l));
      });
      await room.connect(url, t, { autoSubscribe: true });
      window.room = room;
    }, [liveKit, token("user_900_1")]);
    await speak(speaker, liveKit, "user_990039_1");
    await listener.waitForTimeout(9000);
    const { heard, levels } = await listener.evaluate(() => ({ heard: window.heard, levels: window.levels }));
    const loudest = Math.max(0, ...levels);
    console.log(`heard: ${heard.join(" ")}; loudest ${loudest} in ${levels.length} loudness messages`);
    assert.ok(heard.includes("a") && heard.includes("i"), `both vowels should be heard: ${heard}`);
    // The made-up voice peaks at 0.3 of full scale: about −20 dB on average, 0.6 or so.
    assert.ok(loudest > 0.4, `the voice should be heard loud: ${loudest}`);
    // At most 20 a second over 9 seconds.
    assert.ok(levels.length <= 9 * 20 + 2, `too many loudness messages: ${levels.length}`);
    assert.deepStrictEqual(errors, []);
    console.log("ok   the overlay hears vowels and loudness in a LiveKit room");
  } finally {
    await speaker.evaluate(() => window.room && window.room.disconnect()).catch(() => {});
    await listener.evaluate(() => window.room && window.room.disconnect()).catch(() => {});
    await speaker.close();
    await listener.close();
    await browser.close();
  }
})().catch((e) => {
  console.error(`FAIL ${e.message}`);
  process.exitCode = 1;
});
