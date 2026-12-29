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
const crypto = require("crypto");
const { chromium } = require("playwright");

const server = process.argv[2] || "http://127.0.0.1:7990";
const liveKit = process.argv[3];
const devtools = process.argv[4] || "http://127.0.0.1:9222";
if (!liveKit) {
  console.error("usage: voice_vowels_check.js <FluxTuber address> <LiveKit ws address> [DevTools]");
  process.exit(2);
}

// A LiveKit access token for one person in room "r", signed with the development secret.
function token(identity) {
  const b64 = (o) => Buffer.from(JSON.stringify(o)).toString("base64url");
  const now = Math.floor(Date.now() / 1000);
  const head = b64({ alg: "HS256", typ: "JWT" });
  const body = b64({
    iss: "devkey", sub: identity, nbf: now - 10, exp: now + 600,
    video: { room: "r", roomJoin: true, canPublish: true, canSubscribe: true },
  });
  const sign = crypto.createHmac("sha256", "secret").update(`${head}.${body}`).digest("base64url");
  return `${head}.${body}.${sign}`;
}

(async () => {
  const browser = await chromium.connectOverCDP(devtools);
  const ctx = browser.contexts()[0] || (await browser.newContext());
  const errors = [];
  const open = async () => {
    const page = await ctx.newPage();
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`${server}/overlay`);
    await page.addScriptTag({ url: "/assets/vendor/livekit-client.umd.js" });
    // A click lets the page start its sound.
    await page.mouse.click(5, 5);
    return page;
  };
  const listener = await open();
  const speaker = await open();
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
    await speaker.evaluate(async ([url, t]) => {
      // A buzz at 120 Hz through the formants of each vowel, as tools/overlay/vowel_ear_check.js.
      const mouths = { a: [730, 1090, 2440], i: [270, 2290, 3010] };
      const audio = new AudioContext();
      const rate = audio.sampleRate;
      const voice = (formants, size) => {
        let x = new Float64Array(4000 + size);
        for (let n = 0; n < x.length; n += rate / 120) x[Math.floor(n)] = 1;
        formants.forEach((hz, i) => {
          const r = Math.exp((-Math.PI * [60, 90, 120][i]) / rate);
          const turn = (2 * Math.PI * hz) / rate;
          const y = new Float64Array(x.length);
          for (let n = 0; n < x.length; n++) y[n] = (1 - r) * x[n] + 2 * r * Math.cos(turn) * (y[n - 1] || 0) - r * r * (y[n - 2] || 0);
          x = y;
        });
        const out = x.slice(4000);
        const peak = out.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
        return Float32Array.from(out, (v) => (0.3 * v) / peak);
      };
      const seconds = 3;
      const buffer = audio.createBuffer(1, rate * seconds * 2, rate);
      buffer.getChannelData(0).set(voice(mouths.a, rate * seconds), 0);
      buffer.getChannelData(0).set(voice(mouths.i, rate * seconds), rate * seconds);
      const source = audio.createBufferSource();
      source.buffer = buffer;
      source.loop = true;
      const out = audio.createMediaStreamDestination();
      source.connect(out);
      source.start();
      const LK = window.LivekitClient;
      const room = new LK.Room();
      await room.connect(url, t);
      await room.localParticipant.publishTrack(out.stream.getAudioTracks()[0], { source: LK.Track.Source.Microphone, dtx: false, red: false });
      window.room = room;
    }, [liveKit, token("user_990039_1")]);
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
