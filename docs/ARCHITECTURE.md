# Architecture

FluxTuber is a **decentralised, self-hosted service for shared PNGTubing in Fluxer** that also
works completely on its own. Every instance is independent: a streamer at home
runs one in private mode; a host with a VPS runs an open or moderated one for a group. Instances
can share avatars by link (§5), and none of them depends on a central server.

## 1. In one picture

```text
 Fluxer (gateway + LiveKit voice)        Twitch EventSub      SyrnykCast app API
        │ bot session, outgoing only            │ outgoing           │ outgoing
        ▼                                        ▼                    ▼
 ┌──────────────────────────── fluxtuber (one Rust program) ───────────────────────────┐
 │ library: avatars/*.fluxtuber, roster.json   hub: who speaks   redeems: queue, limits │
 │ HTTP: control page /, overlay /overlay, JSON API /api/*, events /ws                  │
 └──────────────────────────────────────────────────────────────────────────────────────┘
        ▲ http://127.0.0.1:7878                     ▲
   streamer's browser (control page)         OBS browser source (overlay)
```

All connections to outside services go **out** from the program. In private mode nothing has to
be reachable from the internet, so no open ports, domain or 24/7 machine are needed.

## 2. Parts of the code

| Crate | What it does | State |
|---|---|---|
| `fluxtuber-face` | FluxTuber's own face tracking: OpenSeeFace's face and landmark models run with tract on camera pictures, their output read into eyes, mouth and head angles. No camera I/O; the server reads the camera (feature `camera`, `face/camera.rs`). | done, not tried with a real camera |
| `fluxtuber-format` | Reads and writes `.fluxtuber` files, checks them as hostile input. | done |
| `fluxtuber-server` | The `fluxtuber` program: library, roster, hub, HTTP, overlay, the public door for friends, collabs with other rooms (over the door or by key with iroh, `src/p2p.rs`), the microphone inside the program, face tracking from OpenSeeFace. | done for 0.0.1, tested against imitations of the outside services |
| `fluxtuber-import` | Remix (Godot Variant), RahiTuber (XML), Krita (`.kra`), OpenRaster (`.ora`) and PSD importers; turns each into a `.fluxtuber` rig, lists what it could not carry over and what parts it found. Used by `POST /api/import`; `GET /api/drawing-template?lang=uk` gives an empty `.ora` with one named layer per part. | done |
| `fluxtuber-link` | Shared pieces of the outside clients: link state shown on screens, HTTP client, backoff, address checks. | done |
| `fluxtuber-fluxer` | Fluxer gateway bot: discovery, Identify/Resume, heartbeat, voice state tracking, follows one person into voice, keeps the LiveKit grant. | done, tested against a pretend instance |
| `fluxtuber-studio` | Native settings app (iced): wizard and manual settings, avatars, editor, Fluxer, rewards, guide (§9). | 12 pages in both languages (start, Fluxer voice, microphone, camera, OBS, avatars, «Пульт», room, rewards, effects, guide, settings) |
| `fluxtuber-room` | Rooms and collabs as plain data and rules, no I/O: invites, members, devices, the instance key and its signed hello, welcome and bind (`fed.rs`), links by key (`key_link.rs`). | done |
| `fluxtuber-redeems` | Redeem rules and dispatcher (targets, cooldowns, pace, repeats), SyrnykCast app client (pairing, events socket, mark done) and Twitch client (device sign-in, refresh, EventSub socket). The server keeps rules in `redeems.json` and tokens in `secrets.json` (mode 600) and sends `effect` / `stop_effects` events to the overlay. | done, tested against mocks |

## 3. Who is speaking

The Fluxer gateway has no speaking event (RESEARCH §1); LiveKit sends speaker updates only to a
participant subscribed to the audio (RESEARCH §2). Built on 2026-12-17:

1. `crates/fluxtuber-fluxer` signs in to the gateway with the streamer's **bot token**, tracks
   voice states, and joins the voice channel of the person it follows (the streamer's Fluxer ID),
   following moves and leaving when they leave. Refusals (op 12) pause rejoining for a minute.
2. From `VOICE_SERVER_UPDATE` it keeps the LiveKit address and token (the "grant") in memory only.
3. The server (`src/fluxer.rs`, `src/fluxer_http.rs`) hands the grant over `/ws/voice?key=` to
   **one** overlay at a time (the voice lease). The key is a random 128-bit value in
   `fluxer-secrets.json` and is part of the OBS link (`/overlay?voice=KEY`), because whoever has
   the grant can listen to the channel. Other overlays with the key wait in standby and take
   over when the first one closes.
4. That overlay (`assets/voice.js`) loads the vendored `livekit-client` (2.26.3, Apache-2.0,
   `assets/vendor/`) only when a grant arrives, joins with auto-subscribe so LiveKit sends
   speaker updates, never attaches audio, and reports `ActiveSpeakersChanged` as speaking
   messages. The identity `user_{id}_{connection}` (or `m:{id}`, or the `fluxer.user_id`
   attribute) gives the Fluxer ID; the bot is skipped.
5. The hub de-duplicates them; every overlay animates from the usual `/ws` stream. When the
   listening overlay closes, its speakers are set silent.

Why not in Rust: the `livekit` crate needs libwebrtc and clang ≥ 21 (RESEARCH §2), which would
make Docker images and PKGBUILDs heavy. The browser in OBS already has WebRTC.

Other speaking sources feed the same hub: test buttons, the local microphone for the streamer's
own avatar (the microphone page, and the microphone inside the program), guests' microphones in
a room, linked rooms in a collab, and `POST /api/speaking` for other tools.

Not checked against a real Fluxer: the sandbox can not reach fluxer.app and its proxy does not
pass WebSocket upgrades. Tests use a pretend instance (`fluxtuber-fluxer/tests/gateway.rs`,
`fluxtuber-server/tests/fluxer.rs`); the LiveKit bundle was loaded in headless Chromium.

## 4. Access modes (maintainer's model, 2026-12-17)

| Mode | Who sets avatars | Needs | State |
|---|---|---|---|
| `private` (default) | The streamer, for everybody. Friends are picked by Fluxer ID, from the voice channel, or from a server's member list. | Nothing open to the internet. | works (the ID, voice, a member list) |
| `open` | Each person signs in with Fluxer on the public door's page `/join` and sets their own avatar. | Public address or VPS, HTTPS (the public door). | works since 2026-12-29 (one lasting invite that lets people in, new on each start) |
| `moderated` | Like `open`, but the host approves each new person. | Same as `open`. | works since 2026-12-29 (the same invite, whose people wait for the host) |

Roles: **host** (owns the server, sees everything), **streamer** (has an overlay link, chooses
who appears on their stream, sets up redeems paid with their own channel points), **guest**
(changes only their own avatar). In private mode host and streamer are the same person.

Redeems always name their target by Fluxer ID. A redeem setup belongs to a streamer; a guest can
never attach a redeem to someone else's avatar.

## 5. One avatar everywhere

A friend wants to pick an avatar once and appear on every streamer's stream. Options:

1. **A shared open instance** (`--access open` on a VPS). Every streamer gets their own overlay
   link; every guest signs in with Fluxer and keeps one avatar. Simple, but one server serves
   everyone.
2. **Avatar link**: a guest publishes their `.fluxtuber` file at a URL on any open instance;
   private servers can "follow" that URL and refresh it. Avatars stay with their owners,
   streamers keep full control. Recommended next step after the open mode.
3. A federated directory of instances: bigger, later, only if people ask.

## 6. Ports, UPnP and reaching the server from outside

- Private mode needs **no** open ports.
- For `open`/`moderated`, the honest options are: a VPS with a reverse proxy (Caddy) and
  HTTPS; or a tunnel (Cloudflare Tunnel, Tailscale Funnel) from a home computer.
- UPnP port mapping is planned as an **opt-in** button with a plain warning. It fails behind
  CGNAT (common with mobile and many home ISPs), many routers turn UPnP off, and it exposes the
  server without HTTPS, so it is never on by default.
- For a collab between two rooms, neither needs a door: a link by key lets one room's iroh
  endpoint reach the other's directly or through a relay (n0's by default, the host's own, or
  none). It opens one UDP port (7880 first) only once such a link is used
  ([CONNECTIVITY.md](instance-voice/CONNECTIVITY.md) §3.2).

## 7. Pieces the maintainer did not name (R26)

| Piece | Why | When |
|---|---|---|
| Strict checks of avatar files, size limits, zip-bomb protection | Files come from strangers | **now** |
| Host-name check against DNS rebinding; changes and sockets refused when their `Origin` is another site; uploads need a custom content type | A web page must not control a local server | **now** |
| Built-in example avatars and an "Add example" button | See it work before drawing anything | **now** |
| Ukrainian and English interface | Maintainer's audience | **now** |
| Health endpoint `/api/health` and `fluxtuber health` (no curl needed in the image) | Docker health checks, "is it running?" | **now** |
| "Start when I log in" switch (XDG autostart, any init system) | Streamers should not need a terminal | **now** |
| Per-scene overlay links (`?only=`, `?size=`, `?gap=`, `?all=`, `?marks=`, `?pictures=`) | One OBS scene per friend or layout | **now** |
| Avatar editor at `/editor` (`assets/editor*.js`): pictures or full-canvas layers, roles guessed from file names, live preview, save or download | R18, beginners need no other program | **now** |
| Guides in `docs/guide/` (avatar, OBS, rewards), Ukrainian and English | R17 | **now** |
| First-run wizard (language, mode, Fluxer bot, OBS link) | Few clicks for beginners | done: the studio's start page asks how you stream and ticks each step itself |
| Pick friends from the voice channel / member list | R23 | done (2026-12-27), not tried with the real Fluxer |
| Drag avatars into place on a preview of the scene; saved layouts | Positions per scene | done (2026-12-28): layouts on the OBS page, `?layout=` in the link |
| Export / import of all settings as one backup file | Moving to a new computer | done (2026-12-23), without passwords or keys |
| Undo for deletions | Beginners make mistakes | done for people, reward rules and avatars (2026-12-22) |
| Redeem rate limits, cooldowns, a "stop all effects" button | Raids and spam | **now**, per-viewer cooldowns too |
| Offline behaviour: keep the last state, show a quiet "Fluxer is unreachable" note on the control page only | Fluxer outages must not break the stream | done (2026-12-28): the bot keeps trying, and the window's «Голос Fluxer» page and its checkup say Fluxer does not answer |
| Log of who joined, approvals, bans (moderated mode) | Moderation | in: the room log (`room-log.jsonl`) |
| Sign-in sessions, CSRF tokens, HTTPS-only cookies, per-account rate limits | Open mode safety | in: `__Host-` session cookies (HttpOnly, Secure), forms only from the door's own origin, limits per address and per guest |
| Update check (only shows a note, never downloads by itself) | Maintainer's update channel | later |
| Accessibility: keyboard control, focus rings, reduced motion option | Everyone | partly now (the browser pages pass axe-core's WCAG 2 A and AA checks, 2026-12-29; their only motion, the loudness bar, stops sliding for reduced motion) |

## 8. Security and privacy defaults

- Listens on `127.0.0.1` unless told otherwise; warns when it listens on the network.
- No secret is ever written to the repository; tokens live in the data folder with mode 0600.
- Avatar files, Remix and RahiTuber files are parsed as hostile input with hard limits.
- The overlay shows only people on the streamer's roster who are visible, never everybody in the
  voice channel.
- Fluxer OAuth asks for `identify` only.

## 9. The settings app

The maintainer does not want to set things up in a browser tab. Decision:

- **`fluxtuber-studio`**: a native Rust + iced 0.14 program for everything the streamer sets up:
  avatars, the avatar editor, the Fluxer bot, the OBS link, viewer rewards, and a step-by-step
  guide on what to draw and where it goes. Like SyrnykCast it has two ways side by side: a
  beginner path ("Просто": a wizard and a checklist that ticks itself) and a manual path
  ("Вручну": every setting).
- **`fluxtuber` stays the headless core**: overlay, API, bot, redeems. The studio talks to it
  over the same local HTTP API and `/ws` the web page uses, at `127.0.0.1:7878` by default. If
  nothing answers, the studio starts `fluxtuber` as a separate process, so closing the window
  never stops the overlay during a stream. One API means one set of tests and no second place
  where settings live.
- **The web control page stays** as the fallback for a server in a container, on a VPS or
  reached from a phone on the home network. It gets no new features first; the studio does.
- **The overlay stays an OBS browser source.** Options weighed:
  - OBS plugin (C or Rust over libobs FFI): built per OBS version and platform, GPL-2 when it
    links libobs, and it would still need WebRTC in-process for LiveKit, which brings back
    libwebrtc (§3). Too heavy for the gain.
  - A native window captured by OBS: window capture costs more than a browser source, and
    transparency under Wayland is unreliable.
  - Browser source: OBS already runs its browser; the overlay draws only when something moves
    (CSS transitions and timers while speaking or during an effect) and loads LiveKit only in
    the one listening overlay. Cheapest, works everywhere OBS does.
- Studio rendering: tiny-skia (CPU) by default so it never competes with the game or OBS for the
  GPU; no redraw while idle; one window; `ICED_BACKEND=wgpu` remains possible.

## 10. Several Fluxer instances and future federation

Facts behind this are in RESEARCH §1 "Instances and federation": anyone can run Fluxer on their
own domain, IDs are unique only per instance, and there is no federation yet.

### Built now (2026-12-18)

- **People are `<snowflake>@<instance host>`.** `fluxtuber_fluxer::identity::PersonId` reads
  `123` and `123@chat.example.org:8443`; hosts are lowercased. A bare ID means "on the home
  instance", the one in `fluxer.json`. Every ID stored before this change is bare and keeps its
  meaning, so no data was migrated.
- **One stored form per person.** The server turns whatever comes in (page, settings window,
  rule) into the short form for the home instance and the full form for any other
  (`Fluxer::stored_id`), so `42@fluxer.app` and `42` are one roster entry.
- **Moving home rewrites IDs.** When the streamer points the bot at another instance,
  `PUT /api/fluxer/address` rewrites the roster and the redeem rules with `identity::rehome`:
  old bare IDs get the old host, full IDs on the new home lose it. The person to follow is
  cleared, because it was an account on the old instance. Test: `tests/instances.rs`.
- **`home_host` in `GET /api/fluxer`**, so pages can show and compare it.
- **Room for more instances in `fluxer.json`.** `other_instances` is read and written back as
  it is. This version runs only the home bot; a newer version can fill the list without a
  new file format, and an older one will not erase it.
- Base URLs come only from discovery or the hand-typed gateway address, per instance; nothing
  is hard-coded except the default `https://fluxer.app` when the field is empty.

### Later, in this order

1. **Several bots at once**: one entry per instance in `other_instances` (instance, gateway,
   whom to follow), tokens in `fluxer-secrets.json` keyed by host, one gateway task each. The
   voice view and the overlay's LiveKit side become per instance; speaking events already carry
   the person's full ID. LiveKit identities `user_<id>_<conn>` get the host of the bot's
   instance before they reach the hub.
2. **Picking friends from any instance** in the studio: the voice page lists each bot's channel
   with its host.
3. **Avatar records between FluxTuber servers**: a guest's `.fluxtuber` file plus a small signed
   record `{person: "123@host", avatar_sha256, updated}`. Each FluxTuber server gets an Ed25519
   key pair on first start; the public key is served at `/.well-known/fluxtuber`. A server that
   follows another fetches records over HTTPS and checks the signature and the hash before it
   uses the file. This is ARCHITECTURE §5 option 2 with a signature, so a mirror or a cache can
   never swap someone's avatar. It needs the open mode first (people sign in to publish their
   own avatar).
4. **Proving that a person owns an ID** across instances: only with Fluxer sign-in on that
   instance (OAuth2 `identify`). Until Fluxer itself federates, FluxTuber trusts the instance
   that signed the person in, never an ID someone typed.
5. If Fluxer ever ships federation, its own user addresses replace the host part; the stored
   form above can be rewritten with the same `rehome`-style pass.
