// What the checks of the public door share: a stand-in Fluxer that knows one person and agrees
// to every sign-in, and a page that visits the door as through the host's Caddy.
"use strict";
const assert = require("assert");
const http = require("http");

// A Fluxer that knows one person and agrees to every sign-in.
function fakeFluxer(door) {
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


// Calls the private address of FluxTuber and answers with its JSON.
function api(server) {
  return async (method, route, body) => {
    const reply = await fetch(`${server}${route}`, {
      method,
      headers: { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (!reply.ok) assert.fail(`${method} ${route}: ${reply.status} ${await reply.text()}`);
    return reply.json();
  };
}

// Starts the stand-in Fluxer and points FluxTuber at it, with a bot token and a client secret
// that only it takes.
async function setUp(call, door) {
  const fluxer = await fakeFluxer(door);
  await call("PUT", "/api/fluxer/address", { instance: `http://127.0.0.1:${fluxer.address().port}` });
  await call("PUT", "/api/fluxer/token", { token: "123456789.guest-check-not-a-real-token" });
  await call("PUT", "/api/room/oauth-secret", { secret: "guest-check-secret" });
  return fluxer;
}

// Caddy forwards the browser's https origin and says the visit came over https. Two things a
// plain-http check can not do in a browser are done here instead: a page can not change its
// own Origin header, and the browser keeps no secure cookie from plain http. So the form posts
// and Fluxer's answer are sent from here, as Caddy would pass them on, and their answers,
// cookies included, handed to the page; the kept cookies go with every visit.
async function viaCaddy(page, context, door) {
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
}

// Makes an invite that lets people in at once and signs Petro in through it, ending on the
// guest page.
async function signIn(page, call, door) {
  const auto = await call("POST", "/api/room/invites", { label: "Open", auto_approve: true });
  await page.goto(auto.link.replace(/^https:\/\/[^/]+/, door));
  await page.waitForFunction(() => !document.getElementById("guest-join").hidden);
  await Promise.all([page.waitForURL(`${door}/guest`), page.click("button.primary")]);
  await page.waitForFunction(() => !document.getElementById("guest-avatar").hidden);
}

module.exports = { api, setUp, viaCaddy, signIn };
