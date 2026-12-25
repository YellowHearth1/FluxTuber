// Checks pairing a guest's own FluxTuber program in a real Chromium (DESIGN.md §5.3): the
// program asks to pair, the guest opens its address, signs in through a stand-in Fluxer, sees
// the same code and the program's name, says yes, and the program collects its token.
// Not part of check.sh, for the same reason as pages_check.js. Started like guest_check.js:
//   node tools/browser/pair_check.js http://127.0.0.1:7997 http://localhost:7996 [DevTools address]
"use strict";
const assert = require("assert");
const path = require("path");
const { chromium } = require("playwright");
const door_ = require(path.join(__dirname, "guest_door.js"));

const [server, door, devtools] = process.argv.slice(2);
if (!server || !door) {
  console.error("usage: node tools/browser/pair_check.js <server> <public door> [DevTools address]");
  process.exit(2);
}

const api = door_.api(server);

// What the program sends: JSON with no page origin and no cookie.
async function program(route, body) {
  const reply = await fetch(`${door}${route}`, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Forwarded-Proto": "https" },
    body: JSON.stringify(body),
  });
  assert.ok(reply.ok, `${route}: ${reply.status}`);
  return reply.json();
}

(async () => {
  const fluxer = await door_.setUp(api, door);
  const started = await program("/guest/pair", { device_name: "Petro's laptop" });
  assert.match(started.code, /^[A-Z0-9]{3}-[A-Z0-9]{3}$/);
  assert.strictEqual(started.sign_in_url, `https://localhost/guest?pair=${started.pair_id}`);
  const collect = () => program("/guest/pair/collect", { pair_id: started.pair_id, pair_secret: started.pair_secret });
  assert.deepStrictEqual(await collect(), { state: "waiting" });

  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext({ locale: "en-US" });
  const page = await context.newPage();
  try {
    await door_.viaCaddy(page, context, door);
    // The address the program opened; the guest is not signed in yet.
    await page.goto(started.sign_in_url.replace("https://localhost", door));
    await page.waitForFunction(() => !document.getElementById("guest-nothing").hidden);
    assert.ok(await page.$eval("#guest-pair", (el) => el.hidden), "nothing to approve before signing in");

    await door_.signIn(page, api, door);
    await page.waitForFunction(() => !document.getElementById("guest-pair").hidden);
    assert.strictEqual(await page.textContent("#guest-pair-code"), started.code);
    assert.match(await page.textContent("#guest-pair-ask"), /«Petro's laptop» asks to talk for you/);
    await page.click("#guest-pair-yes");
    await page.waitForFunction(() => /connected/.test(document.getElementById("guest-pair-done").textContent));

    const collected = await collect();
    assert.strictEqual(collected.state, "approved");
    assert.ok(collected.device_token.length >= 40);
    assert.deepStrictEqual(await collect(), { state: "gone" }, "the token is handed out once");
    const room = await api("GET", "/api/room");
    assert.strictEqual(room.devices.length, 1);
    assert.strictEqual(room.devices[0].name, "Petro's laptop");

    // The id is forgotten: a reload asks nothing again.
    await page.reload();
    await page.waitForFunction(() => !document.getElementById("guest-avatar").hidden);
    assert.ok(await page.$eval("#guest-pair", (el) => el.hidden));
    assert.ok(await page.$eval("#guest-pair-done", (el) => el.hidden));
    console.log("pairing: ok");
  } finally {
    await context.close();
    await browser.close();
    fluxer.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
