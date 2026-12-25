// Checks the guest page of the public door in a real Chromium: an invite link shows the
// sign-in button with the host's label, a wrong link and an error from the sign-in say why,
// and the page sends no referrer.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a FluxTuber with an empty data folder, started with its public door on the same host
// name the browser uses:
//   fluxtuber --listen 127.0.0.1:7997 --public-host 127.0.0.1 \
//     --public-listen 127.0.0.1:7996 --trusted-proxy 127.0.0.1 --data-dir DIR
// It points the bot at an address where no Fluxer answers, so no Fluxer is reached. Usage:
//   node tools/browser/guest_check.js <server address> <public door address> [DevTools address]
"use strict";
const assert = require("assert");
const { chromium } = require("playwright");

const [server, door, devtools] = process.argv.slice(2);
if (!server || !door) {
  console.error("usage: node tools/browser/guest_check.js <server> <public door> [DevTools address]");
  process.exit(2);
}

async function api(method, route, body) {
  const reply = await fetch(`${server}${route}`, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.json();
}

async function shown(page, id) {
  return page.$eval(`#${id}`, (el) => !el.hidden);
}

(async () => {
  await api("PUT", "/api/fluxer/address", { instance: "http://127.0.0.1:9" });
  await api("PUT", "/api/fluxer/token", { token: "123456789.guest-check-not-a-real-token" });
  await api("PUT", "/api/room/oauth-secret", { secret: "guest-check-secret" });
  const made = await api("POST", "/api/room/invites", { label: "For Petro", uses: 1, hours: 24 });
  const token = made.link.split("/join/")[1];
  assert.ok(token.length >= 32, made.link);

  const browser = devtools ? await chromium.connectOverCDP(devtools) : await chromium.launch();
  const context = await browser.newContext({ locale: "en-US" });
  const page = await context.newPage();
  try {
    const reply = await page.goto(`${door}/join/${token}`);
    assert.strictEqual(reply.headers()["referrer-policy"], "no-referrer");
    await page.waitForFunction(() => !document.getElementById("guest-join").hidden);
    assert.strictEqual(await page.textContent("#guest-label"), "For Petro");
    assert.strictEqual(await page.inputValue("#guest-invite"), token);
    assert.strictEqual(await page.textContent("button.primary"), "Sign in with Fluxer");
    assert.ok(!(await shown(page, "guest-problem")));

    await page.goto(`${door}/join/not-a-real-invite-token`);
    await page.waitForFunction(() => !document.getElementById("guest-problem").hidden);
    assert.match(await page.textContent("#guest-problem"), /does not work/);
    assert.ok(!(await shown(page, "guest-join")));

    await page.goto(`${door}/guest`);
    await page.waitForFunction(() => !document.getElementById("guest-nothing").hidden);

    await page.goto(`${door}/guest?e=declined`);
    assert.match(await page.textContent("#guest-problem"), /cancelled/);
    await page.goto(`${door}/guest?e=something-new`);
    assert.match(await page.textContent("#guest-problem"), /Something went wrong/);

    const control = await page.goto(`${door}/`);
    assert.strictEqual(control.status(), 404, "the control page is not behind the door");
    console.log("guest page: ok");
  } finally {
    await context.close();
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
