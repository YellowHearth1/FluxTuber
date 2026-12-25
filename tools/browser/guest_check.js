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
const http = require("http");
const path = require("path");
const { chromium } = require("playwright");

const RIG = path.join(__dirname, "..", "..", "crates", "fluxtuber-server", "assets", "rig.fluxtuber");

// A Fluxer that knows one person and agrees to every sign-in.
function fakeFluxer() {
  const server = http.createServer((req, res) => {
    const url = new URL(req.url, "http://x");
    const json = (body) => {
      res.writeHead(200, { "Content-Type": "application/json" });
      res.end(JSON.stringify(body));
    };
    if (url.pathname === "/.well-known/fluxer") {
      const here = `http://127.0.0.1:${server.address().port}`;
      json({ endpoints: { gateway: `ws://127.0.0.1:${server.address().port}/gateway`, api: here } });
    } else if (url.pathname === "/v1/oauth2/authorize") {
      // The real one would redirect to the registered https address. This one sends the
      // browser on with a page of its own, so the step back is a new visit the check can see.
      const state = encodeURIComponent(url.searchParams.get("state"));
      const back = `${door}/auth/fluxer/callback?code=c1&amp;state=${state}`;
      res.writeHead(200, { "Content-Type": "text/html" });
      res.end(`<meta http-equiv="refresh" content="0;url=${back}">`);
    } else if (url.pathname === "/v1/oauth2/token") {
      json({ access_token: "t1", token_type: "Bearer" });
    } else if (url.pathname === "/v1/oauth2/userinfo") {
      json({ id: "4242", username: "petro", global_name: "Petro", avatar: null, bot: false, system: false });
    } else if (url.pathname === "/v1/oauth2/token/revoke") {
      res.writeHead(200);
      res.end();
    } else {
      res.writeHead(404);
      res.end();
    }
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}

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
  const fluxer = await fakeFluxer();
  await api("PUT", "/api/fluxer/address", { instance: `http://127.0.0.1:${fluxer.address().port}` });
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

    // Signing in, as through the host's Caddy.
    // Caddy forwards the browser's https origin and says the visit came over https. Two
    // things a plain-http check can not do in a browser are done here instead: a page can not
    // change its own Origin header, and the browser keeps no secure cookie from plain http. So
    // the form posts and Fluxer's answer are sent from here, as Caddy would pass them on, and
    // their answers, cookies included, handed to the page; the kept cookies go with every visit.
    await page.route(`${door}/**`, async (route) => {
      const request = route.request();
      const headers = { ...request.headers(), "x-forwarded-proto": "https" };
      const kept = await context.cookies(door);
      if (kept.length) headers.cookie = kept.map((c) => `${c.name}=${c.value}`).join("; ");
      const direct = request.method() === "POST" || request.url().includes("/auth/fluxer/callback");
      if (!direct) return route.continue({ headers });
      if (headers.origin) headers.origin = "https://localhost";
      const reply = await route.fetch({ headers, maxRedirects: 0 });
      return route.fulfill({ response: reply });
    });
    const auto = await api("POST", "/api/room/invites", { label: "Open", auto_approve: true });
    await page.goto(auto.link.replace(/^https:\/\/[^/]+/, door));
    await page.waitForFunction(() => !document.getElementById("guest-join").hidden);
    await Promise.all([page.waitForURL(`${door}/guest`), page.click("button.primary")]);
    await page.waitForFunction(() => !document.getElementById("guest-avatar").hidden);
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
