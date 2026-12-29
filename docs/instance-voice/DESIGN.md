# FluxTuber instance voice: guests' own microphones, Fluxer sign-in, collabs between instances

_Written 2026-12-18. Design only; the stages are in §11. Builds on
`docs/PLAN-PNGTUBER.md` (§3.1 persons, §3.2 speaking sources, §3.4 rooms, Stage A local
microphone, Stage E rooms) and refines its Stage E._

## Коротко українською

Буде два рівноправні способи дізнатися, хто говорить, і хост вмикає один, другий або обидва:

1. **Бот у голосовому каналі Fluxer** (як зараз).
2. **Кімната на інстансі**: ти даєш другові посилання-запрошення, він входить через Fluxer
   (FluxTuber бачить лише його ID та ім'я), ти натискаєш «Пустити», він завантажує свій аватар,
   і його програма FluxTuber або сторінка в браузері (і на телефоні) слухає його мікрофон
   **у нього вдома** і шле на твій сервер тільки «говорю / мовчу» та гучність від 0 до 15.
   Звук нікуди не йде. Розмовляти ви можете де завгодно: у Fluxer, будь-де ще або в одній кімнаті.

**Колаб двох інстансів**: ти й інший селфхостер обмінюєтеся посиланням, кожен із вас підтверджує
з'єднання у себе, і далі ваші сервери діляться аватарами та «хто говорить» своїх людей. На обох
стрімах видно всіх. Звук і тут не передається.

Чого це вимагає: гості мають достукатися до твого сервера. Як це зробити з динамічною IP і
закритими портами, описує окремий файл `CONNECTIVITY.md` у цій теці. Сторінка мікрофона в
браузері працює лише через HTTPS, це правило самих браузерів. У застосунку Fluxer треба додати адресу
повернення після входу і скопіювати «секрет клієнта» у FluxTuber (одна інструкція з кнопками).

Що не перевірено: вхід через Fluxer на живому інстансі, мікрофон у браузері телефона у фоні,
усі цифри витрат (це оцінки, їх треба виміряти, коли буде код).

## 0. Inputs and how they were checked

| Source | What was read | Date |
|---|---|---|
| FluxTuber `b7503a9` | `README.md`, `docs/ARCHITECTURE.md` (§3 voice, §4 access modes, §6 ports, §7, §8, §10 instances), `docs/REQUIREMENTS.md`, `docs/RESEARCH.md`, `src/hub.rs`, `src/http.rs` (host guard, routes), `src/main.rs` (access modes refused) | 2026-12-18 |
| `docs/PLAN-PNGTUBER.md` | whole file | 2026-12-18 |
| Fluxer source, `github.com/fluxerapp/fluxer` commit `795013fc` (2026-12-18), AGPL-3.0, read only | `fluxer_api/src/api/oauth/{ApplicationService,OAuth2Service,OAuth2TokenConstants}.ts`, `utils/ParseClientCredentials.ts`, `fluxer_common/js/fluxer-schema/src/domains/oauth/OAuthSchemas.ts`, `LimitConstants.ts` | 2026-12-18 |
| Fluxer docs | `docs.fluxer.com/http-api/oauth2/` (stored copy of 2026-12-17) | 2026-12-18 |

Marks: **[src]** read in Fluxer's source; **[doc]** Fluxer docs; **[gk]** general knowledge, not
re-checked here; **[est]** an estimate to be measured.

## 1. What Fluxer's OAuth2 really offers (facts this design rests on)

These go into `docs/RESEARCH.md` §1 with this date when the design is built.

- Only the **authorization code** grant (`response_type=code`), plus `refresh_token`. PKCE
  supports `S256` only; a code issued with a challenge needs the verifier. **[doc]**
- **The client secret is always required** at `/v1/oauth2/token`, introspect and revoke:
  `authenticateClient` throws `MissingClientSecretError` when it is absent. There are no public
  clients. **[src]** → The guest's app or browser can never finish the sign-in itself; **the
  host's server** exchanges the code. A guest app signs in through the host (pairing, §5.3).
- **Every Fluxer application has a bot, a client secret and up to 10 redirect URIs**:
  `createApplication` makes all three. **[src]** → The streamer's existing FluxTuber bot
  application is also the OAuth client: no second application, just add a redirect URI and copy
  the client secret.
- Redirect URIs must be **HTTPS, or HTTP only for `localhost`/`*.localhost` and IP literals**
  ("Redirect URIs must use HTTPS, or HTTP for localhost and IP addresses only"). Matching is on
  normalised URLs, exact otherwise. Max 10 per application. **[src][doc]** → A random-name
  tunnel (Cloudflare "quick tunnel") breaks sign-in each time its address changes; the guide asks
  for a stable name.
- Scope `identify` gives `GET /v1/oauth2/userinfo`: `sub`, `id`, `username`, `discriminator`,
  `global_name`, `avatar`, `avatar_color`, `flags`, `bot`, `system`. `email` is a separate scope
  that we never ask for. **[doc]**
- Lifetimes: code 10 min single use; access token 7 days; refresh token 30 days. Revoke:
  `POST /v1/oauth2/token/revoke`. **[src][doc]** → We use the access token once for userinfo and
  revoke it at once; FluxTuber never keeps Fluxer tokens of guests.
- `state` is optional and echoed back, at most 256 characters (also `code`, `redirect_uri`).
  **[doc]**
- Rate limits per minute: authorize/consent 60, token 120, userinfo/introspect 120, revoke 120.
  **[doc]**
- Fluxer has no federation and IDs are per instance (RESEARCH §1). An OAuth application lives on
  one instance, so **a host accepts sign-ins only from instances where it has an application**.
  The person ID stays `id@host` (`identity::PersonId`).
- Not documented and not checked: whether a self-hosted Fluxer enables OAuth for third-party
  apps the same way; what the consent screen shows for an app that also has a bot. First live
  test on the maintainer's instance.

## 2. Goals and non-goals

Goals:

1. **Instance voice**: the host's server learns who speaks from the guests' own microphones,
   without a bot in a voice channel. The Fluxer-bot mode stays; the host picks one or both.
2. Guests join by an **invite link** to the host's instance, sign in **only with Fluxer**, are let
   in by the host, and **upload their own avatars**.
3. **Decentralised collabs**: the host of one instance links with another instance; both screens
   show everyone's avatars.

Non-goals:

- Carrying audio. No sound, no recording, no speech recognition ever leaves the guest's device.
  People talk in whatever voice app they like.
- A central server, a directory of instances, or federation beyond direct, approved links (§7.6).
- Replacing Fluxer sign-in with passwords or other providers (authorisation only through
  Fluxer). A later "Twitch sign-in" is out of scope.

## 3. Speaking sources: both modes side by side

Today `Hub` keeps a set of Fluxer IDs that speak (`hub.rs`). PLAN §3.2 already makes the source
explicit and adds a level. This design fixes the merge rules.

```text
SpeakingSignal { person: PersonKey, source: Source, on: bool, level: u8 /* 0..=15 */, at: Instant }
Source = Test | Api | FluxerBot { instance } | LocalMic | Member { member_id } | Linked { link_id }
```

Per person the hub keeps the latest signal **per source** and derives one state:

| Person setting «Звідки брати голос» | Rule |
|---|---|
| Автоматично (default) | `Member`/`LocalMic`/`Linked` (own microphone) wins while its link is up; otherwise `FluxerBot`. |
| Лише мікрофон / Лише Fluxer | Only that source. |
| Будь-що | Speaking if any source says so (OR), level = max. |

Extra rules:

- **Fluxer mute wins** when the bot sees the person: `self_mute` or `self_deaf` from the voice
  state forces silent (fixes "muted in Fluxer but the browser still hears me").
- **Stale guard**: a source that sent nothing for 2 s while `on` is turned off; a closed member
  link sets that source off at once.
- **Delay per person** (−300…+300 ms, default 0) for lining the avatar up with the voice the
  viewers hear, because the guest's own signal usually arrives *earlier* than their voice through
  Fluxer's SFU **[est]**. Applied in the hub, before the overlay event.
- The overlay events gain `level` (`Speaking { person, speaking, level }`); old overlays ignore it.
  Bounce-by-loudness (PLAN Stage C) uses it.

Studio, «Голос» page: two switches, «Бот у голосовому каналі Fluxer» and «Мікрофони гостей
(кімната)», each with its own checklist. Either, both or neither may be on.

## 4. Reaching the host and the two listeners

> **Split of work.** Transport and reachability (friends with dynamic IPs and closed ports
> joining with just a key or link, NAT, the invite key format, reconnects, avatar sync) are
> designed in `CONNECTIVITY.md` in this folder. Where the two files differ on
> those subjects, **CONNECTIVITY.md wins**; §4.2, §4.3, the token format in §5.1 and the avatar
> transfer in §7.3 below only state what this design needs from the transport. This file owns
> sign-in, approval, roles, speaking sources and the wire content.

### 4.1 Split the server into a local and a public listener

Exposing today's API to the internet would expose the control page, roster edits, redeem setup
and the voice grant. So instance voice adds a **second listener**:

| Listener | Default address | Routes |
|---|---|---|
| Local (as today) | `127.0.0.1:7878` | everything: control page, overlay, studio API, `/ws`, `/ws/voice` |
| Public (new, off by default) | `127.0.0.1:7879`, meant to sit behind a tunnel or reverse proxy | only `/join/*`, `/auth/fluxer/*`, `/guest/*` (pages, uploads, `/guest/ws`), `/fed/*`, `/.well-known/fluxtuber`, `/api/health` |

The routers are built from separate `Router`s, so an admin route cannot leak onto the public
listener by a missing check; a test asserts the public router's route list. The host guard
(`host_guard` in `http.rs`) allows the configured public name only on the public listener.

The VPS case (OBS and the studio on another computer than the server) needs remote admin:
later, through a studio pairing that issues an **admin device token** (same pairing code as §5.3,
scope `admin`). Not in the first stages.

### 4.2 HTTPS is required

- Browsers allow `getUserMedia` and `AudioWorklet` only in a **secure context** (HTTPS or
  `localhost`) **[gk]**. A phone on the home Wi-Fi opening `http://192.168.1.10:7879` gets no
  microphone. So the browser mic page needs HTTPS, and so does Fluxer's redirect unless the host
  is an IP literal.
- Supported setups, in the guide in this order: a named tunnel (Cloudflare Tunnel with the host's
  domain, Tailscale Funnel) from the home PC; a VPS with Caddy; an advanced "LAN only" mode
  (`http://<lan-ip>` redirect, app guests only, warned in the studio).
- FluxTuber never terminates public TLS itself in the first stages (fewer moving parts and
  certificate code); it reads `X-Forwarded-Proto`/`Forwarded` only from a configured proxy
  address (`--trusted-proxy 127.0.0.1`) and refuses public sign-in when the request did not come
  over HTTPS.
- UPnP stays opt-in and gives plain HTTP, so it does not serve browser guests (ARCHITECTURE §6).

### 4.3 NAT (requirements; the mechanism is in CONNECTIVITY.md)

Every connection goes **out** from the side that cannot be reached: guests always dial the host;
in a collab the less reachable instance dials the other (§7.3). No hole punching, no WebRTC: the
data is a few hundred bytes a second, so a relay through a reachable instance costs nothing worth
the complexity. When neither collab partner is reachable, one uses a tunnel or both join a third
instance (a VPS FluxTuber) as guests or links.

## 5. Guests: invite, Fluxer sign-in, approval, avatar

### 5.1 Invites

Host in the studio, «Кімната» → «Запросити»: label («Для Петра»), uses (default 1), expiry
(default 24 h; 1 h / 24 h / 7 d / no expiry with a warning), «Пускати без мого підтвердження»
(default off). Result: link `https://<public>/join/<token>` with a copy button and a QR code.

- Token (exact link/key format: CONNECTIVITY.md; these are the minimum properties): 128 random
  bits, base64url (22 characters), from the OS RNG. Stored only as
  SHA-256 in `room.json`; compared in constant time. Never logged (the request log masks
  `/join/*`).
- Revoking an invite stops new sign-ins through it; members already in stay until kicked.
- Join page sends `Referrer-Policy: no-referrer`, so the token does not reach Fluxer in the
  `Referer` header of the sign-in redirect.
- Access modes map onto this: `private` = no public listener; invites need the public listener
  and work in any mode; `moderated` = a permanent public join page `/join` whose sign-ins always
  wait for approval; `open` = the same page with auto-approve. R24 is met by the same code.

### 5.2 Sign-in with Fluxer (browser)

```text
guest ─GET /join/<token>────────────────▶ host: page "увійти через Fluxer", what is shared
guest ─POST /auth/fluxer/start {invite}─▶ host: checks invite, makes state (128 bit) + PKCE
                                           verifier, stores {state → verifier, invite, instance,
                                           expires 10 min}, sets __Host-ft_pre cookie bound to state
guest ◀─302 <fluxer webapp>/oauth2/authorize?client_id&redirect_uri&scope=identify
         &response_type=code&state&code_challenge&code_challenge_method=S256
guest ── consents in Fluxer ──▶ 302 https://<public>/auth/fluxer/callback?code&state
host:  state matches cookie and is unused → POST /v1/oauth2/token (client_id, client_secret,
       code, redirect_uri, code_verifier) → GET /v1/oauth2/userinfo → POST /v1/oauth2/token/revoke
       → person = <id>@<fluxer host>; bot/system accounts refused; banned person refused
       → join request (pending) or member (auto-approve) → session cookie
```

- The Fluxer instance is picked by a button per configured instance («Увійти через fluxer.app»,
  «… через chat.example.org»). Its URLs come from discovery (`/.well-known/fluxer`), as for the
  bot. Client ID = the application ID already known from the bot token; the **client secret** is
  typed once in the studio and kept in `fluxer-secrets.json` (mode 600) keyed by host.
- Fluxer sign-in proves only "this browser controls Fluxer account X on instance Y". The host
  still decides who gets in.
- We keep: Fluxer ID, instance, `username`, `global_name`, avatar hash (for the profile-picture
  fallback from docs/STATUS.md, "Still missing for shared overlays"). Nothing else, no tokens.

### 5.3 Sign-in for the guest's FluxTuber app (pairing)

The app cannot hold a client secret, so it borrows the browser sign-in:

1. App: `POST /guest/pair {invite, device_name}` (the invite only when the guest is not in the
   room yet) → `{pair_id, pair_secret, code: "K7M-4QX", sign_in_url, expires_in: 600}`.
2. App opens the system browser at `sign_in_url` (the join page with `?pair=<pair_id>`) and shows
   the code. The guest signs in with Fluxer (§5.2); the page then asks «Чи бачиш у програмі код
   K7M-4QX?» and the guest confirms. Matching codes stop a pairing link someone else started.
3. App polls `POST /guest/pair/collect {pair_id, pair_secret}` (every 2 s, 60 per minute cap):
   `waiting` → `approved {device_token, person}` | `denied` | `gone`. The token is handed out
   once; a wrong secret reads as `gone`.

Built (`src/pairing.rs`, room `devices.rs`): pairings live in memory for 10 minutes, at most 100;
the page keeps the pairing id in the tab's session storage while the guest signs in and asks
through `GET /guest/api/pair/{id}` and `POST /guest/pair/{id}/approve|deny`. A member has at most
5 programs (the oldest goes); the host sees them in `/api/room` `devices` (no token or hash) and
takes one back with `DELETE /api/room/devices/{id}`; leaving, a kick or a ban ends them all. The
program talks on `/guest/ws` with `Authorization: Bearer <device token>`; a token taken back
closes its socket with `{"t":"status","standing":"revoked"}`.

This is the SyrnykCast app-pairing shape FluxTuber already speaks as a client
(`fluxtuber-redeems`), so it is known. The device token is 256 bits, stored hashed,
listed under the member as «FluxTuber на <device_name>», revocable on its own.

### 5.4 Approval

Studio «Кімната» → «Чекають»: Fluxer avatar, display name, `id@instance`, which invite, when.
Buttons «Пустити», «Відмовити», «Заблокувати». Also a desktop notification and a red dot on the
page. The guest's page shows «Чекаємо, поки <host> пустить тебе» and updates by itself.

- Pending requests: at most 20 at once; the oldest expire after 24 h.
- A ban is by person ID (`id@instance`) and survives invites; «Розблокувати» in the member list.
- «Вигнати» removes the member, revokes all sessions and devices, closes their sockets, keeps or
  deletes their avatar (host chooses; deleted by default after 7 days).
- Join log (ARCHITECTURE §7 "Log of who joined"): `room-log.jsonl`, rotated at 1 MB, no tokens.

### 5.5 The guest's page and avatar

After approval the browser page `/guest` (Ukrainian/English, phone width checked) offers:

1. **Аватар**: upload a `.fluxtuber`, or 2–4 pictures turned into one by the same
   `editor-core.js` the web editor uses; or pick from the host's shared examples.
2. **Перевірити мікрофон**: device choice, live meter, threshold slider with the noise floor
   marked, «Говорю ось так» calibration (3 s), headphone advice (§6.4).
3. **Почати**: starts sending; a big «Вимкнути мікрофон» toggle; «Покинути кімнату»; «Видалити мене»
   (removes their avatar and member record, logs them out).
4. **Show me on linked rooms** checkbox (on by default, explained in one line, §7.4).

The host can require «Аватари гостей — після мого перегляду» (default **on**): a new or changed
avatar shows a placeholder (their Fluxer picture) until approved in the studio.

## 6. What goes over the wire, and the guest clients

### 6.1 Only levels, computed on the guest's device

Analysis on the guest side, the same in Rust (app) and JavaScript (page), with a shared test
vector file so both agree (property test in `check.sh`, like `tools/chroma/`):

- Frames of 20 ms; RMS → dBFS. Noise floor = slow minimum tracker (rises 1 dB/s, falls at
  once).
- `on` when level > threshold for 40 ms (attack); `off` after 250 ms below it (hold). Defaults:
  threshold = floor + 12 dB, user slider −30…+30 dB around it.
- `level` = clamp((dB − floor) / 30 dB, 0, 1) × 15, rounded: 16 steps are plenty for a bounce and
  reveal nothing about what is said.
- Muted by the guest → `on:false` once, then silence on the wire.
- Phoneme/mouth shapes (PLAN Stage D) may later add one code (`a|e|s|p|w|scream`), computed on
  the device; still no audio.

### 6.2 Member link protocol v1

One WebSocket per device: browser `wss://<public>/guest/ws` (session cookie, `Origin` must be the
host's public origin), app the same path with `Authorization: Bearer <device_token>`. Text frames,
JSON, tagged `t`, at most 1 KiB each:

| Direction | Frame | Meaning |
|---|---|---|
| client → host | `hello {v:1, client:"web"\|"app/0.0.x"}` | first frame; wrong `v` → close 4400 |
| | `sp {s, on, lv}` | speaking change or level change; `s` = sequence, host drops out-of-order |
| | `mute {on}` | guest pressed mute |
| | `ping` | every 20 s |
| host → client | `welcome {member, room_name, limits {sp_per_s, max_avatar_bytes}}` | |
| | `status {approved\|waiting\|kicked\|banned}` | approval changes live |
| | `avatar {sha256, state: pending\|ok\|rejected, reason?}` | review result |
| | `pong` | |

Sending rules: `sp` on every on/off change at once; while on, a level change of ≥ 1 step at most
10 times a second; nothing while silent. Host limits: 20 `sp`/s per device (excess dropped, close
4429 after 10 s of excess), 3 devices per member, idle close after 45 s without a frame.
Avatars go over HTTP (`PUT /guest/avatar`, content type `application/x-fluxtuber`), not the socket.

### 6.3 Guest clients

- **Browser page** (`assets/guest*.js`, no framework, like the other pages): `getUserMedia` with
  `echoCancellation`, `noiseSuppression`, `autoGainControl` **off** by default for stable levels
  (on as a switch), an `AudioWorklet` that does §6.1 and posts only `{on, lv}` to the page, which
  sends `sp` frames. Reconnect with backoff 1 → 30 s.
- **FluxTuber app**: the guest's own `fluxtuber` server does the capture (PLAN Stage A puts the
  microphone into the server with `cpal`) and holds the member link (`src/member_link.rs`, client
  side). The studio gets «Приєднатися до кімнати» (paste link → pairing §5.3 → status). Benefits
  over the browser: works with the screen off, global push-to-talk later, and the guest's own
  overlay keeps working if they stream too. The same client code is the base for collabs (§7).
- **Phones**: the browser page only. Mobile browsers usually stop the microphone when the tab
  goes to the background or the screen locks, and some phones give the mic to one app at a time,
  so a guest talking in the Fluxer mobile app on the same phone may get nothing **[gk, not
  verified]**. The page says so and suggests the Fluxer-bot mode for phone-only guests. This is a
  main reason to keep both modes.

### 6.4 Echo and mutes

The guest's mic also hears the other people from their speakers; browser echo cancellation only
removes sound played by the same page **[gk]**, not by the Fluxer app. Defences: headphone advice
on the mic page, the calibration step, the threshold slider, and the Fluxer-mute rule of §3 when
the bot also sees the guest.

## 7. Collabs between instances (decentralised)

### 7.1 Instance identity

On first start each server makes an **Ed25519 key pair** (`instance-key.json`, mode 600), the
plan of ARCHITECTURE §10.3. `GET /.well-known/fluxtuber` on the public listener:
`{v:1, name, key: "ed25519:<base64>", fed: "/fed", software: "fluxtuber/0.0.x"}`. The **key**, not
the host name, is the instance's identity; the fingerprint is shown as 4 groups of 4 characters
(«A1B2-C3D4-E5F6-0789») so two hosts can compare it in a Fluxer DM.

### 7.2 Linking with approval on both sides

1. Host A, «Кімната» → «З'єднатися з іншою кімнатою» → «Створити посилання для колабу»:
   `https://a.example/fed/invite/<token>` (single use, 24 h, hashed like §5.1).
2. Host B pastes it into their studio. B's server fetches A's `/.well-known/fluxtuber` over
   HTTPS, B's studio shows «Кімната "<A name>", ключ A1B2-…, адреса a.example. З'єднатися?».
   B confirming is **B's approval**.
3. B's server dials A: `wss://a.example/fed/ws` with the invite token and a signed hello
   `{v, from_key, to_key, nonce, ts, invite}` signed by B; A answers with its own signature over
   B's nonce. Timestamps within 5 minutes; nonces remembered 10 minutes (no replays).
4. A's studio shows «Кімната "<B name>" (ключ …) хоче з'єднатися» → «Прийняти» is **A's
   approval**. Until then nothing but the handshake flows.
5. Both pin each other's key (trust on first use, confirmed by the fingerprint). A later key
   change refuses the link until a host approves again.

Either side can «Розірвати»: the socket closes, the other's people leave the screen at once,
cached avatars are deleted after 7 days (or at once by a button).

### 7.3 One socket, both directions

The side that dialled keeps one WebSocket (`/fed/ws`) for both directions; if both are
reachable, the one that accepted the invite dials. Frames are the member-link frames of §6.2
plus:

| Frame | Meaning |
|---|---|
| `roster {people:[{person, name, avatar_sha256, updated, verified:"fluxer-oauth"}]}` | full list of this side's shared people; sent on connect and on change |
| `sp {person, s, on, lv}` | speaking of one shared person |
| `bye {reason}` | the host broke the link |

Which side dials, reconnects and how avatar bytes travel follow CONNECTIVITY.md; the rule here
is only that avatars are addressed by hash. Provisional form: `GET /fed/avatar/<sha256>` with a link-bound bearer token, read by
the `fluxtuber-format` hostile-input reader, checked against the hash, cached.

### 7.4 Whose people are shared

- A side shares **its own members and its host** only (people who signed in to it with Fluxer
  or its own `me`), and only those whose «показувати мене у з'єднаних кімнатах» is on. It never
  forwards people it received from another link: **no transitive federation**, so no loops and no
  trust chains. Three instances that want one screen link pairwise, or join one hub instance.
- Records are statements of the sending instance: "instance K says person `42@fluxer.app` signed
  in through Fluxer". The receiver shows them as «через <K name>». The same person known locally
  and through a link: the local record wins; the remote one is a second variant the host can pick.
- Fluxer sign-in reach spreads through links: B's guests from an instance where A has no OAuth
  application still appear on A's screen, vouched for by B.

### 7.5 On screen

Remote people join the roster as read-only entries (avatar, name, instance tag); the local host
still controls visibility, order and per-stream overrides, as with any friend. Overlay option
`?room=all|local|linked` and «show only who is connected» apply to them too. Done 2026-12-26:
while a link is up its people count as in voice on this side (`Hub::set_linked_on`), and a side
whose bot is in a voice channel shares only who is in it there, so both streams show the same
people.
Viewer effects across streams keep PLAN §3.5 step 4: forwarded only if the other host turned on
«ефекти від глядачів друзів», with a pace limit. Done 2026-12-26: frame `effect {person, play}`
carries the play with its seed and hits, so both streams show the same throw. The receiving
host ticks it per link (`effects`, off by default); at most one every 2 s; a play that just came
over the link is not sent back for 10 s; costumes from the other side are not put back after a
reload. Expressions and toggles belong to the side the avatar comes from: it sends `mood`
frames as they change (and after each roster), the other side only shows them; a rule there
asks with `mood_ask`, which plays under the same per-link yes and pace. This stands in for the
per-expression `viewer_ok` marks of PLAN §3.5 step 4, which are not built.

### 7.6 Latency

Guest → host: one WebSocket hop, roughly half a round trip (10–60 ms in one country) plus
analysis (20 ms frame + 40 ms attack) **[est]**. Through a collab: one more hop to the other
instance (+10–60 ms) **[est]**. Fluxer's own voice reaches listeners through its SFU, so the
avatar usually moves a little *before* the voice is heard; the per-person delay (§3) lines it
up. To be measured in Stage E2 with timestamps in `sp` frames on a test build.

## 8. Security (threat model in short)

Assets: the host's control API and voice grant, members' sessions, the room's members' identities,
the host machine. Attackers: anyone on the internet who finds the public address, a guest who
misbehaves, a linked instance that misbehaves, a malicious avatar file.

| Threat | Defence |
|---|---|
| Admin API reached from the internet | Separate public router and listener (§4.1); public listener off by default; route-list test |
| Guessing or leaking invites | 128-bit tokens, hashed, expiry, use count, revocation, `no-referrer`, masked in logs |
| OAuth login CSRF / code injection | `state` bound to a `__Host-` pre-session cookie and single use; PKCE S256; exact redirect URI; code exchanged only server-side |
| Stolen Fluxer tokens | We keep none: access token revoked right after `userinfo`; client secret mode 600, never in API replies or logs |
| Session theft / CSRF | `__Host-ft_session`, `HttpOnly`, `Secure`, `SameSite=Lax`, 256-bit, stored hashed, 30-day sliding expiry; state-changing requests need JSON or the custom upload content type plus `Origin` check |
| Cross-site WebSocket | `Origin` must equal the public origin for cookie sockets; app and federation sockets use bearer tokens |
| Flooding | Token buckets: join page 30/min/IP, `/auth/fluxer/start` 10/min/IP, pair 6/min/IP, collect 60/min, pending ≤ 20, members ≤ 25 (setting), uploads 10/h/member, `sp` 20/s/device, frames ≤ 1 KiB, sockets ≤ 3/member, idle timeouts; bounded queues everywhere |
| Malicious avatar | `fluxtuber-format` hostile-input reader, file ≤ 8 MiB, ≤ 20 MiB per member, picture ≤ 4096 px and a total pixel budget, zip ratio limit; served with the exact image type, `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox`; no SVG; optional host review (§5.5) |
| Bad linked instance | Mutual approval, pinned Ed25519 keys, signed handshake with nonce and time, per-link caps (people ≤ 50, avatar cache ≤ 200 MiB, `sp` ≤ 200/s), no forwarding of third parties, one-click break |
| Impersonation across instances | Person IDs carry the Fluxer host; remote records shown «через <instance>»; local verified record wins |
| Privacy | No audio leaves the guest device; only 16-step levels; minimal profile fields; «Видалити мене»; the join page says exactly what is kept |
| IP behind a proxy spoofed | `Forwarded`/`X-Forwarded-*` read only from `--trusted-proxy` |

Before the maintainer exposes a host to the internet: a security review, and the OAuth part against a mock Fluxer that tries wrong `state`, reused
codes, a wrong verifier and a bot account.

## 9. Resource cost [est, measure in each stage]

| Piece | Memory | CPU | Network |
|---|---|---|---|
| Host, public listener idle | < 1 MB extra | 0 % | 0 |
| Host, per connected guest | ~64 KiB (task + buffers) | ~0 % (≤ 10 small JSON frames/s while talking) | ~0.5 KB/s in while talking, ~0 silent |
| Host, 25 guests talking at once | < 5 MB extra | < 1 % of one core | ~12 KB/s in |
| Collab link | ~100 KiB + avatar cache (≤ 200 MiB cap, on disk) | ~0 % | speaking of shared people + one download per avatar change |
| Guest browser page | AudioWorklet + page ~5–10 MB | < 1 % on a phone | as above |
| Guest app | mic capture in the guest's `fluxtuber` (PLAN Stage A target < 1 %, < 15 MB) | | as above |

Targets for the check scripts: server with 25 fake guests sending 10 `sp`/s stays under 15 MB RSS
and 1 % CPU (same `/proc` method as the 2026-12-17 measurements).

## 10. Code layout (suggestion)

- `crates/fluxtuber-room` (new, no I/O in the core): invites, join requests, members, bans,
  sessions (hash, expiry), rate buckets, the §6.2 and §7.3 frame types with serde, the §3 merge
  rules, the §6.1 level analyser (pure, shared with `tools/level/` JS via test vectors).
- `fluxtuber-server`: `src/public_http.rs` (public router), `src/fluxer_oauth.rs` (start,
  callback, exchange, userinfo, revoke; tested against an axum mock like the redeem clients),
  `src/room.rs` (state in `room.json`, mode 600 for hashes), `src/member_link.rs` (host side and
  client side), `src/federation.rs`, `assets/guest*.js` + `assets/level-worklet.js`.
- `fluxtuber-studio`: page «Кімната» (invites with QR, waiting, members, devices, bans, links),
  «Приєднатися до кімнати» in guest mode, OAuth setup steps on the Fluxer page (redirect URI to
  copy, client secret field), «Звідки брати голос» per person.
- Dependencies to ask the maintainer about (licence + supply-chain check first): `ed25519-dalek`
  (federation), a QR crate for the studio; `cpal` already comes with PLAN Stage A. OAuth, cookies
  and rate limits are a few hundred lines on the existing `reqwest`/`axum`; no OAuth crate needed.
  `sha2`/`rand`: check what `Cargo.lock` already has before adding.

## 11. Stages, fitting PLAN.md

PLAN.md's Stage E («Rooms») becomes E1–E5 below. Stage A (local microphone) stays where it is
and is a prerequisite only for E3. E1 can start right after the editors item.

| Stage | Size | Delivers | Can be tried | Needs |
|---|---|---|---|---|
| **E1 Public door and Fluxer sign-in** | M | public listener (§4.1), trusted proxy, invites with QR, Fluxer OAuth (§5.2), join requests and approval (§5.4), guest page with avatar upload and host review (§5.5), bans, log; `moderated`/`open` stop being refused (R24) | send a friend a link, the friend signs in with Fluxer, you approve, their avatar appears in your overlay (still voiced by the bot) | a reachable HTTPS address (CONNECTIVITY.md), redirect URI + client secret in the Fluxer app |
| **E2 Browser mic** | M | hub sources, levels and merge rules (§3, PLAN §3.2), member link protocol (§6.2), browser mic page with calibration (§6.3), level analyser + JS/Rust test vectors, latency timestamps, measurements (§9) | friend opens the page on a PC, talks, avatar moves without any bot; switch «Звідки брати голос» | E1 |
| **E3 App guests** | M | pairing (§5.3), member-link client in `fluxtuber`, studio «Приєднатися до кімнати», device list and revocation | friend with FluxTuber joins from the app, mic works with the browser closed | E2, PLAN Stage A |
| **E4 Collabs** | L | instance keys and `/.well-known/fluxtuber`, collab invites, mutual approval, signed handshake, roster + avatar sync by hash, speaking relay, break link, overlay `?room=` | two FluxTubers (yours and a friend's) show each other's people on both streams | E2, `ed25519-dalek` (ask) |
| **E5 Collab extras** | M | viewer effects forwarded with consent (PLAN §3.5.4), per-person delay tuning screen, «show only who is connected», remote admin pairing for VPS hosts | effects from one stream play on the other with permission | E4, PLAN Stage D |

Where it stands (2026-12-25): E1 is in, QR codes of new invites in the studio included, and
since 2026-12-29 the `--access` modes too: `open` and `moderated` give the door the lasting page
`/join`, which leads to one invite with no limit (id `door`, a new token on each start). E2's browser microphone is in, with a
threshold slider instead of the calibration step, and without shared test vectors or latency
measurements. Of §3, the «Автоматично» rule is in (an own microphone, the microphone page or a
guest's, wins over Fluxer voice while it is connected), Fluxer mute wins, and the per-person
choice is the roster's `voice` (`auto`, `mic`, `fluxer`, `any`). The 2 s stale guard is in for
the microphone page, guests' pages and the program's link to a friend's room: each repeats
`sp` at least every second while talking (`hub::KEEP`), and the server turns a source off after
2 s with nothing (`hub::STALE`). A collab link is not guarded this way: its pings and the break
of the link do the job. The per-person delay is in as 0 to 500 ms (`voice_delay_ms` on the
roster, «Затримка рота» on the person's card): only while the avatar follows the person's own
microphone, and only for what the overlays are told; the server's own state changes at once.
Negative delays are left out: an avatar can not move before the signal arrives. E3 is in: pairing (§5.3), the member-link client in the server (`member_link.rs`,
fed by the microphone inside the program), the studio's «Кімната друга» card on the Room page,
and the host's device list with «Відключити». The client takes only HTTPS addresses, plain HTTP
only on this computer for trying things out. E4 has begun: instance keys
(`instance-key.json`, mode 600), `/.well-known/fluxtuber`, single-use collab links
(`/fed/invite/<token>`, a day), the signed hello and welcome of §7.2 with nonces and a 5 minute
clock window (`fluxtuber-room` `fed.rs`), approval on both sides, pinned keys and breaking the
link, with the studio's «Колаб з іншою кімнатою» card. §7.3 is in too, over the one socket:
`roster`, `sp`, `want` and avatars as binary messages in pieces of up to 60 KiB (SHA-256 of
the file, its length and the piece's start, then the bytes), so no message of the socket is
over about 60 KiB, also before the handshake is checked. A file is checked by the hostile-input
reader and kept as `linked-<hash>` until the next start. A side
shares its own people the host ticked and members who did not untick «показувати мене» on their
page; people from links are never passed on. Remote people are not kept in the stream list:
`/api/state` adds them with `via`, read-only. A link leaves at most 200 MiB of avatars per
session; the overlay's `?room=local|linked` picks whose people a scene shows. Not yet: a local
variant of a person known through a link.

Each stage: requirement rows, RESEARCH facts (§1 here), Ukrainian + English texts, guide pages
(«Як запросити друга», «Як з'єднатися з іншою кімнатою», «Тунель для початківців»), `check.sh`,
window check, docs/STATUS.md, and a security pass before anything is reachable from the internet.

## 12. Requirement rows to add

Request: the self-hoster's server should be able to
take speaking straight from guests' microphones, with Fluxer as an add-on; a collab partner gets a
link to the host's instance, uploads an avatar after the host lets them in, and signs in only
with Fluxer; both ways (bot and instance) must exist; instances should be able to collab with
each other and show all avatars on one screen.

| # | Requirement |
|---|---|
| R38 | Instance voice: the host's server learns who speaks from each guest's own microphone, sending only speaking state and loudness, never audio. |
| R39 | Fluxer-bot voice and instance voice both exist; the host turns on either or both and picks the source per person. |
| R40 | Guests join by an invite link, sign in only with Fluxer, wait for the host's approval, and upload their own avatars. |
| R41 | Two self-hosted instances can link after both hosts approve, and each shows the other's people and avatars on screen. |

## 13. Open questions for the maintainer (one at a time, when the stage needs them)

1. E1: «Аватари гостей — після мого перегляду» on by default (recommended), or show at once?
2. E1: usual setup: home PC with a tunnel, or a VPS? (PLAN §6 question 2; decides which guide
   comes first.)
3. E4: should guests be shown on linked rooms by default (recommended: yes, with the checkbox),
   or only after each guest ticks it?

## 14. Not checked

- No code was written or run. Fluxer OAuth facts come from its source at `795013fc` and its docs;
  a live sign-in against fluxer.app or the maintainer's instance has not happened.
- Mobile browser microphone behaviour in the background and with the Fluxer app open on the same
  phone **[gk]**.
- Every figure in §7.6 and §9 is an estimate.
- Whether self-hosted Fluxer instances allow OAuth for third-party apps without extra operator
  settings.
