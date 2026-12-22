// Checks that the microphone page keeps the avatar talking while its tab is in the background,
// behind another tab of the same window. Browsers slow down background tabs, and a stream would
// lose the avatar's mouth if this page stopped listening there.
//
// Headless Chromium shows every tab as visible, and Playwright keeps pages it drives visible
// too, so this check needs a Chromium with a window (for example in Xvfb) started with
// --use-fake-ui-for-media-stream --use-fake-device-for-media-stream
// --autoplay-policy=no-user-gesture-required, and talks to it over the DevTools protocol
// directly. Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a running FluxTuber with an empty data folder; it adds one person (Fluxer ID 990033)
// and takes them off the list again at the end. Usage:
//   node tools/browser/mic_background_check.js <server address> <DevTools address>
"use strict";
const assert = require("assert");

const [server, devtools] = process.argv.slice(2);
if (!server || !devtools) {
  console.error("usage: node tools/browser/mic_background_check.js <server address> <DevTools address>");
  process.exit(2);
}
const PERSON = "990033";
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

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

// A new tab in the browser's window, and a way to run code in it.
async function openTab(url) {
  const tab = await (await fetch(`${devtools}/json/new?${url}`, { method: "PUT" })).json();
  const socket = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail; });
  let next = 1;
  const run = (expression) => new Promise((done, fail) => {
    const id = next++;
    socket.addEventListener("message", function answer(msg) {
      const reply = JSON.parse(msg.data);
      if (reply.id !== id) return;
      socket.removeEventListener("message", answer);
      if (reply.result && reply.result.exceptionDetails) fail(new Error(JSON.stringify(reply.result.exceptionDetails)));
      else done(reply.result && reply.result.result ? reply.result.result.value : undefined);
    });
    socket.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true } }));
  });
  const close = async () => {
    socket.close();
    await fetch(`${devtools}/json/close/${tab.id}`);
  };
  return { run, close };
}

// Reads the server every 100 ms for the given time: how often talking turned on or off.
async function changesFor(ms) {
  const seen = [];
  for (let i = 0; i < ms / 100; i++) {
    seen.push(await talkingNow());
    await sleep(100);
  }
  return { changes: seen.filter((v, i) => i > 0 && v !== seen[i - 1]).length, seen: seen.map(Number).join("") };
}

async function main() {
  await api("PUT", `/api/participants/${PERSON}`, { display_name: "Mic", avatar: "example-rig", visible: true });
  const mic = await openTab(`${server}/mic`);
  let front = null;
  try {
    for (let i = 0; i < 50 && !(await mic.run(`document.querySelector('#mic-who option[value="${PERSON}"]') !== null`)); i++) await sleep(100);
    await mic.run(`(() => {
      const who = document.getElementById("mic-who");
      who.value = "${PERSON}";
      who.dispatchEvent(new Event("change"));
      const t = document.getElementById("mic-threshold");
      t.value = "40";
      t.dispatchEvent(new Event("input"));
      document.getElementById("mic-start").click();
    })()`);
    await sleep(1500);
    const before = await changesFor(3000);
    assert.ok(before.changes >= 2, `talking follows the beeps in front: ${before.seen}`);
    front = await openTab("about:blank");
    await sleep(500);
    assert.strictEqual(await mic.run("document.visibilityState"), "hidden", "the microphone tab is behind another");
    const behind = await changesFor(6000);
    assert.ok(behind.changes >= 2, `talking follows the beeps in the background: ${behind.seen}`);
    await mic.run(`document.getElementById("mic-stop").click()`);
    await sleep(300);
    assert.strictEqual(await talkingNow(), false, "stopping leaves the person quiet");
    console.log(`microphone page in a background tab: all checks passed (${before.changes} changes in front, ${behind.changes} behind)`);
  } finally {
    if (front) await front.close();
    await mic.close();
    await api("DELETE", `/api/participants/${PERSON}`);
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
