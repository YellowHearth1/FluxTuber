// Checks that the microphone page hears vowels end to end in a real Chromium: a made-up voice
// that says "a", "i" and "o" in turn (with pauses) plays as a fake microphone, and the vowels the
// overlays are told about must follow it. Not part of check.sh, for the same reason as
// pages_check.js.
//
// First write the voice and start a Chromium that plays it as its microphone:
//   node tools/browser/vowel_mic_check.js --wav vowels.wav
//   chromium --headless --remote-debugging-port=9223 --use-fake-ui-for-media-stream \
//     --use-fake-device-for-media-stream --use-file-for-fake-audio-capture=vowels.wav
// Then, with a running FluxTuber on an empty data folder (it adds one person, Fluxer ID 990045,
// and takes them off the list at the end):
//   node tools/browser/vowel_mic_check.js <server address> <DevTools address of that Chromium>
"use strict";
const assert = require("assert");
const fs = require("fs");

// The same made-up voice as tools/overlay/vowel_ear_check.js: a buzz at 120 Hz through the
// formants of each vowel. 1.2 s of each, 0.5 s of quiet after each, at 48 kHz.
const MOUTHS = { a: [730, 1090, 2440], i: [270, 2290, 3010], o: [570, 840, 2410] };
const RATE = 48000;

function wav() {
  const parts = [];
  for (const formants of Object.values(MOUTHS)) {
    let x = new Float64Array(Math.round(1.2 * RATE));
    for (let t = 0; t < x.length; t += RATE / 120) x[Math.floor(t)] = 1;
    formants.forEach((hz, i) => {
      const r = Math.exp((-Math.PI * [60, 90, 120][i]) / RATE);
      const turn = (2 * Math.PI * hz) / RATE;
      const y = new Float64Array(x.length);
      for (let n = 0; n < x.length; n++) y[n] = (1 - r) * x[n] + 2 * r * Math.cos(turn) * (y[n - 1] || 0) - r * r * (y[n - 2] || 0);
      x = y;
    });
    let peak = 0;
    for (const v of x) peak = Math.max(peak, Math.abs(v));
    parts.push(x.map((v) => (0.5 * v) / peak), new Float64Array(Math.round(0.5 * RATE)));
  }
  const samples = parts.reduce((n, p) => n + p.length, 0);
  const out = Buffer.alloc(44 + 2 * samples);
  out.write("RIFF", 0); out.writeUInt32LE(36 + 2 * samples, 4); out.write("WAVE", 8);
  out.write("fmt ", 12); out.writeUInt32LE(16, 16); out.writeUInt16LE(1, 20); out.writeUInt16LE(1, 22);
  out.writeUInt32LE(RATE, 24); out.writeUInt32LE(2 * RATE, 28); out.writeUInt16LE(2, 32); out.writeUInt16LE(16, 34);
  out.write("data", 36); out.writeUInt32LE(2 * samples, 40);
  let at = 44;
  for (const p of parts) for (const v of p) { out.writeInt16LE(Math.round(v * 32767), at); at += 2; }
  return out;
}

const args = process.argv.slice(2);
if (args[0] === "--wav") {
  fs.writeFileSync(args[1] || "vowels.wav", wav());
  process.exit(0);
}
const [server, devtools] = args;
if (!server || !devtools) {
  console.error("usage: node tools/browser/vowel_mic_check.js --wav <file> | <server address> <DevTools address>");
  process.exit(2);
}
const { chromium } = require("playwright");
const PERSON = "990045";

async function api(method, route, body) {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

async function main() {
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Vowels", avatar: "example-rig", visible: true });
  const heard = [];
  const socket = new WebSocket(`${server.replace(/^http/, "ws")}/ws`);
  socket.onmessage = (msg) => {
    const ev = JSON.parse(msg.data);
    if (ev.t === "vowel" && ev.fluxer_user_id === PERSON && heard[heard.length - 1] !== ev.vowel) heard.push(ev.vowel);
  };
  await new Promise((done) => { socket.onopen = done; });
  const browser = await chromium.connectOverCDP(devtools);
  const context = await browser.newContext({ permissions: ["microphone"] });
  const page = await context.newPage();
  const problems = [];
  page.on("pageerror", (e) => problems.push(`page error: ${e.message}`));
  try {
    await page.goto(`${server}/mic`);
    await page.selectOption("#mic-who", PERSON);
    await page.fill("#mic-threshold", "20");
    await page.click("#mic-start");
    await page.waitForSelector("#mic-stop:not([hidden])");
    // The voice loops every 5.1 s; listen to it twice round.
    await page.waitForTimeout(10500);
    const shown = await page.textContent("#mic-heard");
    const vowels = heard.filter(Boolean);
    for (const v of Object.keys(MOUTHS)) assert.ok(vowels.includes(v), `"${v}" was heard: ${JSON.stringify(heard)}`);
    assert.ok(!vowels.some((v) => !(v in MOUTHS)), `only the vowels said: ${JSON.stringify(heard)}`);
    assert.ok(heard.includes(null), `the vowel goes in the pauses: ${JSON.stringify(heard)}`);
    assert.deepStrictEqual(problems, [], "the page reported errors");
    console.log(`vowels from the microphone page: all checks passed (${JSON.stringify(heard)}; the page shows "${shown}")`);
  } finally {
    await page.click("#mic-stop").catch(() => {});
    socket.close();
    await api("DELETE", `/api/participants/${PERSON}`).catch(() => {});
    await browser.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
