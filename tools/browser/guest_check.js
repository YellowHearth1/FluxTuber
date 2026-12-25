// Checks the guest page of the public door in a real Chromium: an invite link shows the
// sign-in button with the host's label, a wrong link and an error from the sign-in say why,
// and the page sends no referrer. Then a friend signs in through a stand-in Fluxer this script
// runs, sends an avatar from the page, and sees it waiting and then shown after the host's
// check.
// Not part of check.sh, for the same reason as pages_check.js.
//
// Needs a FluxTuber with an empty data folder, started with its public door on the same host
// name the browser uses:
//   fluxtuber --listen 127.0.0.1:7997 --public-host localhost \
//     --public-listen 127.0.0.1:7996 --trusted-proxy 127.0.0.1 --data-dir DIR
// It points FluxTuber at the stand-in Fluxer, so no real Fluxer is reached, and adds the
// header the host's Caddy would add. Usage:
//   node tools/browser/guest_check.js http://127.0.0.1:7997 http://localhost:7996 [DevTools address]
// (the door by the name localhost, where browsers keep secure cookies without HTTPS)
"use strict";
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");
const door_ = require(path.join(__dirname, "guest_door.js"));

const RIG = path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "rig.fluxtuber");

const [server, door, devtools] = process.argv.slice(2);
if (!server || !door) {
  console.error("usage: node tools/browser/guest_check.js <server> <public door> [DevTools address]");
  process.exit(2);
}

const api = door_.api(server);

async function shown(page, id) {
  return page.$eval(`#${id}`, (el) => !el.hidden);
}

(async () => {
  const fluxer = await door_.setUp(api, door);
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

    // Signing in, as through the host's Caddy.
    await door_.viaCaddy(page, context, door);
    await door_.signIn(page, api, door);
    assert.match(await page.textContent("#guest-standing"), /Petro, you are in the room/);
    assert.match(await page.textContent("#guest-avatar-state"), /not sent an avatar/);

    await page.setInputFiles("#guest-avatar-file", RIG);
    await page.click("#guest-avatar-send");
    await page.waitForFunction(() => /waits/.test(document.getElementById("guest-avatar-state").textContent));
    const state = await api("GET", "/api/state");
    assert.deepStrictEqual(state.participants, [], "nothing on stream before the host looks");

    const room = await api("GET", "/api/room");
    const person = room.members.find((m) => m.username === "petro").person;
    assert.strictEqual(room.members.find((m) => m.username === "petro").avatar.review, "pending");
    const review = await context.newPage();
    await review.goto(`${server}/room-review?person=${encodeURIComponent(person)}`);
    await review.waitForFunction(() => document.querySelectorAll("#review-pictures img").length > 0);
    await review.click("#review-show");
    await review.waitForFunction(() => /on stream/.test(document.getElementById("review-status").textContent));
    await review.close();

    await page.reload();
    await page.waitForFunction(() => /is on stream/.test(document.getElementById("guest-avatar-state").textContent));
    const after = await api("GET", "/api/state");
    assert.strictEqual(after.participants.length, 1);
    assert.strictEqual(after.participants[0].display_name, "Petro");
    assert.ok(fs.existsSync(RIG));
    console.log("guest page: ok");
  } finally {
    await context.close();
    await browser.close();
    fluxer.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
