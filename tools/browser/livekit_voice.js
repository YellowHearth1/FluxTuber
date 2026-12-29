// Helpers for the browser checks that need a LiveKit server in development mode
// (`livekit-server --dev`, whose key is `devkey` and secret `secret`).
"use strict";
const crypto = require("crypto");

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

// Opens a FluxTuber page with the LiveKit client loaded; `path` is the page's address on the
// server. A click lets the page start its sound.
async function openPage(ctx, server, path, errors) {
  const page = await ctx.newPage();
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(`${server}${path}`);
  await page.addScriptTag({ url: "/assets/vendor/livekit-client.umd.js" });
  await page.mouse.click(5, 5);
  return page;
}

// Joins the room from `page` as `identity` and speaks a made-up voice there, over and over:
// "a" for three seconds, then "i". Leave with `page.evaluate(() => window.room.disconnect())`.
async function speak(page, liveKit, identity) {
  await page.evaluate(async ([url, t]) => {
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
  }, [liveKit, token(identity)]);
}

module.exports = { token, openPage, speak };
