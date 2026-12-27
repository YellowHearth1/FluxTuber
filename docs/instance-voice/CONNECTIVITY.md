# FluxTuber rooms: reaching the host with just a key (dynamic IPs, closed ports)

_Written 2026-12-18. Design only. This file
is the transport half of `DESIGN.md` in the same folder: DESIGN.md owns sign-in, approval, roles,
speaking sources and the frames; this file owns reachability, the invite key, reconnects and how
avatar bytes travel. Where they differ on those subjects, this file wins (DESIGN.md §4 says so)._

## Коротко українською

**Так, можна.** Другові з динамічною IP і закритими портами нічого відкривати не треба: його
FluxTuber сам дзвонить до тебе (вихідне з'єднання, як браузер відкриває сайт). Якщо в нього
зміниться IP посеред стріму, програма за кілька секунд перепідключиться сама, а його аватар на
цей час просто мовчить.

Єдине, що потрібно: щоб **до тебе** (хоста) можна було достукатися. Три шляхи, від простого:

1. **Відкритий порт у тебе вдома** (або публічна IPv6) + твій Caddy з доменом. Нічого нового
   ставити не треба. Не спрацює, якщо провайдер дає «сіру» IP (CGNAT).
2. **Свій VPS**: тунель WireGuard з VPS до домашнього ПК, Caddy на VPS. Без чужих хмар.
3. **Без домену, без VPS, без відкритих портів**: пряме з'єднання «за ключем» (бібліотека
   iroh: пробиває NAT, а коли не виходить, іде через сервер-посередник). Посередника можна
   поставити на свій VPS однією командою або (лише якщо сам увімкнеш) брати публічних
   посередників n0. Це нова залежність, тож лише з твого «так», і не першим етапом.

Головний випадок (§1.1): друг сам PNGTuber і запускає свій FluxTuber у себе, без селфхосту. Ти
даєш йому ключ колабу (`ftj1.…`), посилання або QR, він вставляє його у «Приєднатися до колабу» у
своїй програмі, ти натискаєш «Прийняти». Його програма сама дзвонить до тебе й тримає одне
з'єднання в обидва боки: його аватар і голос з його мікрофона йдуть до тебе, твої до нього, тож
обидва стріми показують обох. Модель друга приїжджає до тебе сама й оновлюється, щойно він її
змінить; тобі нічого налаштовувати не треба. Вхід через Fluxer потрібен лише гостям без своєї
програми (сторінка з мікрофоном у браузері).

## 0. Inputs and how they were checked

| Source | What | How checked |
|---|---|---|
| FluxTuber `685b57b` | `docs/ARCHITECTURE.md` §1, §3, §6, §10; `Cargo.toml`, `Cargo.lock`; `fluxtuber-format` limits | read the clone |
| `DESIGN.md` (this folder, 2026-12-18 08:12) | §4 listeners, §5 invites and pairing, §6.2 frames, §7 collabs, §11 stages | read |
| `docs/PLAN-PNGTUBER.md` | §3.4 rooms, Stage E | read |
| `iroh` 1.7.0, `iroh-relay` 1.7.0 (crates.io, 2026-12-10) | licence, `RelayMode`, presets, relay access control, default ports, net report, features | **crate source downloaded and read** |
| iroh 1.0 announcement (`iroh.computer/blog/v1`, stored copy 2026-12-17) | wire stability promise, public relay policy, WASM in browser | read |
| iroh self-hosted relay docs (`docs.iroh.computer/iroh-services/relays/self-hosted`) | relay binary, config, TLS | read |
| crates.io API, 2026-12-18 | current versions: `libp2p` 0.57.1, `libp2p-dcutr` 0.15.0, `libp2p-relay` 0.22.0, `str0m` 0.26.0 (MIT OR Apache-2.0), `webrtc` 0.21.4, `turn` 0.17.4, `portmapper` 0.20.3, `rathole` 0.5.0 (last release 2023-10-01) | queried |
| headscale | latest tag 0.29.2 (Gentoo ebuild, pkg.go.dev) | search results only |

**[gk]** marks general knowledge not re-checked here.

## 1. The question split in two

The maintainer asked: a friend with a dynamic IP and closed ports joins the host with only a key,
code or link, without the host setting up the friend's model.

1. **The friend's side is already solved by direction.** Every connection goes **out** from the
   friend to the host (DESIGN.md §4.3). Outgoing connections need no open port, no port forward,
   no fixed IP and no domain on the friend's side; home routers and CGNAT allow them **[gk]**.
   A changing IP only breaks the current connection, which the client re-opens (§5).
2. **The real problem is the host.** Something must accept the friend's connection. Either the
   host is reachable (open port, public IPv6, VPS) or both sides meet through a third machine
   that is (a relay or a tunnel). No design gets around this: two machines that both refuse
   incoming connections need someone reachable at least to introduce them.

### 1.1 The maintainer's main case: a friend's own, non-self-hosted FluxTuber joins a collab

The case: the friend is a PNGTuber too and runs FluxTuber on their
own computer for their own avatar, offline, without self-hosting, because they cannot host. They
want to connect that app to the maintainer's FluxTuber for a collab.

This is a **collab link** (DESIGN.md §7, stage E4) where only one side is reachable:

- The friend's FluxTuber stays as it is: local API on `127.0.0.1`, no public listener, no domain,
  no open port, no Fluxer OAuth application. Offline use is unchanged; the collab needs only
  outgoing internet while it runs.
- The maintainer makes a **collab key** (`kind: "collab"`, §4.2) in «Кімната» → «Колаб з другом» and
  sends it in a Fluxer DM. The friend pastes it into «Приєднатися до колабу»; pasting and pressing
  «З'єднатися» is the friend's approval, the maintainer's «Прийняти» is the maintainer's (DESIGN §7.2).
- The **friend's app dials** the maintainer's (DESIGN §7.3: the less reachable side dials) over T1 or
  T2 and keeps that one connection for **both directions**: the friend's `me` (avatar by hash,
  §6, plus speaking from the friend's own microphone, PLAN Stage A, or from the friend's Fluxer
  bot) goes to the maintainer, and the maintainer's shared people come back. So **both streams show both
  avatars**, each streamer keeps placement and visibility on their own overlay, and nobody sets
  up anyone else's model.
- No Fluxer sign-in is needed for this case: the friend's instance key, pinned on the maintainer's side
  after «Прийняти», is the identity (DESIGN §7.2 step 5). Fluxer sign-in stays for guests who join
  as members without their own FluxTuber (browser mic page, DESIGN §5).
- If the friend's IP changes, the friend's app reconnects (§5); the maintainer's overlay shows the
  friend silent for the 15 s grace, and the friend's overlay does the same for the maintainer.

## 2. Options for reaching the host

"Friend needs" is beyond the FluxTuber app itself. "Third party" means a machine neither the host
nor the friend runs.

| # | Option | Host needs | Friend needs | Third party | Browser guests | New code / deps | Verdict |
|---|---|---|---|---|---|---|---|
| A | Port forward (IPv4) or open firewall port (IPv6) at home + DDNS name + Caddy (HTTPS) | router access, no CGNAT, a domain | nothing | none (DDNS provider aside) | yes | none (DESIGN §4 listener) | **first choice when possible** |
| B | Own VPS: Caddy on the VPS, WireGuard tunnel VPS → home (home dials out) | a VPS, WireGuard setup | nothing | none | yes | none in FluxTuber; a guide | **first choice behind CGNAT** |
| C | FluxTuber itself on the VPS (open/moderated host) | a VPS | nothing | none | yes | remote admin (DESIGN §4.1, later) | fine for groups; OBS then reads the VPS |
| D | Third-party tunnel (Cloudflare Tunnel, Tailscale Funnel) | an account there | nothing | **yes**, and it sees traffic in clear at its edge (TLS ends there) **[gk]** | yes | none | documented only as "if you already use it" |
| E | UPnP / NAT-PMP / PCP port mapping | a router that allows it, no CGNAT | nothing | none | only with a domain + cert | `portmapper` or `igd-next` | opt-in button (ARCHITECTURE §6), never default |
| F | VPN overlay: WireGuard, Tailscale, headscale (self-hosted control, 0.29.2) | run or join the overlay | **install a VPN client, join the network, often root** | none with headscale; Tailscale's control plane otherwise | only inside the overlay | none | rejected as the default: not "just a link", and it gives the friend a network route to the host's machine, wider than one app needs |
| G | **iroh**: QUIC with key-based dialing, NAT traversal, relay fallback (Rust, MIT OR Apache-2.0, 1.7.0) | nothing when direct works; else a relay (own VPS or opt-in public) | nothing | none with own relay or none at all | no (browser needs HTTPS, §3.3) | `iroh` (~200 crates by lockfile names, upper bound) | **recommended for app guests and collabs when A and B do not fit** |
| H | libp2p: DCUtR hole punching + circuit relay v2 (`libp2p-dcutr` 0.15, `libp2p-relay` 0.22) | a relay node for punching | nothing | none with own relay | via WebRTC/WebTransport transports **[gk]** | big modular stack, swarm/behaviour model | rejected: same reach as G, more code to own, no simpler API |
| I | WebRTC (`str0m` 0.26 or `webrtc` 0.21) with STUN + TURN (coturn) | signalling server + TURN on a VPS | nothing | none with own TURN; public STUN otherwise | yes, browsers have WebRTC | ICE/DTLS/SCTP stack, signalling protocol | rejected: needs a reachable signalling server anyway, three moving parts (signalling, STUN, TURN) for a few hundred bytes a second |
| J | Reverse tunnel tool (frp, rathole, `ssh -R`) to a VPS | a VPS | nothing | none | yes, with Caddy | none | works, but B with WireGuard is the same with one tool fewer; rathole had no release since 2023 |

Why G over H and I: an iroh endpoint **is** an Ed25519 public key ("dialing by public key also
makes them mutually authenticated, because each endpoint's public key is its TLS identity",
iroh README), so pinning the host comes free and needs no domain or certificate; the relay is
embeddable with access control (`iroh_relay::server::AccessControl`, `server` feature); it has a
`tls-aws-lc-rs` feature matching the project's TLS choice; and since 1.0 n0 promise that "any
change that affects the wire stability of iroh will always coincide with a major release".

## 3. Recommendation: two transports, one protocol

The frames, sign-in, approval and avatar review stay exactly as DESIGN.md §5–§7 says. Only the
pipe under them differs.

### 3.1 T1 «Веб-двері» (WebSocket over HTTPS): first, always

- What DESIGN.md §4 and §6.2 already plan: the public listener behind a reverse proxy, `wss://`,
  `/guest/ws`, `/fed/ws`, avatars over HTTPS. **No new dependency** (`axum` ws and
  `tokio-tungstenite` with webpki roots are already in `Cargo.toml`).
- Needed for browser guests in any case (secure context for the microphone, DESIGN §4.2).
- Every easy host setup is supported, all with Caddy in front.
  The maintainer's own setup (home port) is the first one built and tested. Guide page «Як зробити,
  щоб друзі до тебе достукалися».
- For a DDNS name use a low TTL (60–300 s) **[gk]**, so guests find the new address soon after the
  host's IP changes (§5).

### 3.2 T2 «Прямий зв'язок за ключем» (iroh): when the host has no public HTTPS

For FluxTuber-app guests (DESIGN E3) and instance collabs (E4) only. Same frames as §6.2, carried
on one QUIC bidirectional stream under the ALPN `fluxtuber/room/1`, framed as length-prefixed JSON
(4-byte big-endian length, ≤ 1 KiB per frame as in DESIGN §6.2). Avatars on separate
unidirectional streams (§6).

Relay mode, a setting in the studio «Кімната» → «Як до мене достукатися» (maps to
`iroh::RelayMode`):

| Setting | `RelayMode` | Works when | Who sees what |
|---|---|---|---|
| «Лише напряму» | `Disabled` | same home network, host port forwarded (UDP), or public IPv6 with the UDP port allowed in nftables | nobody in between |
| «Мій посередник» | `Custom(relay map of the host's own relay)` | always, as long as the relay is up; direct after hole punching when the NATs allow it | the host's own relay sees both public IPs and endpoint keys, never content (iroh: "relay servers can not decode any traffic") |
| «Публічні посередники n0» (**default**, maintainer 2026-12-26; the switch says that a relay sees IP addresses but not what is sent) | `Default` | always | n0's relays see IPs and keys, never content; they are "rate-limited for relayed traffic, which can change at any time" (iroh 1.0 post) |

- The endpoint is built with `presets::Minimal` (crypto provider only), **never** `presets::N0`:
  N0 also publishes the host's addresses to n0's DNS/pkarr server, which is a third-party lookup
  the invite makes unnecessary (the invite carries the addresses, §4).
- iroh's `portmapper` feature (UPnP/NAT-PMP/PCP) is in its default features: build with
  `default-features = false` plus `tls-ring` (the `ring` crate the HTTPS clients already build;
  `tls-aws-lc-rs` would work too), so no router port is opened behind the maintainer's back;
  UPnP stays the opt-in button of ARCHITECTURE §6.
- **Own relay**: `fluxtuber relay --hostname relay.example.org` on a VPS, a small subcommand
  wrapping `iroh_relay::server::Server::spawn` with ACME certificates. It needs TCP 443 (and 80
  for the ACME challenge), optionally UDP 7842 for QUIC address discovery (`DEFAULT_RELAY_QUIC_PORT`).
  Access control: allow only endpoint keys the host's FluxTuber lists (the host, its members, its
  collab partners), pushed to the relay over an authenticated admin channel or kept in a file the
  relay re-reads; iroh-relay's own binary supports `Allowlist`, `Denylist`, `Http` and
  `SharedToken` the same way. Alternatively the stock `iroh-relay` binary (Docker image
  `n0computer/iroh-relay`) with `access = { shared_token = [...] }` **[config shape from source,
  not run]**.
- The relay is an introducer and fallback pipe only. For speaking levels (a few hundred bytes a
  second, DESIGN §6.2) relayed traffic costs nothing worth measuring; avatars pass through it
  once per change.

**Built so far (2026-12-26), collabs only** (`crates/fluxtuber-server/src/p2p.rs`):

- One endpoint per server under its own key in `iroh-key.json` (mode 600). It starts only once
  the host made or pasted a link by key (`p2p.json` keeps `used`), so a FluxTuber that never
  uses one opens no UDP socket and contacts no relay. UDP port 7880 first, any free port when
  it is taken.
- ALPN `fluxtuber/fed/1`: the collab frames of DESIGN §7 on one bidirectional stream, each
  message a kind byte (0 text, 1 binary), a 4-byte big-endian length and its bytes, at most the
  same 60 KiB + head as over the WebSocket.
- After the welcome, the dialled side sends `{"t":"bind","sig":…}`, the instance key's signature
  over the endpoint key the connection reached; the dialler refuses the link (`wrong_key`)
  without it.
- The link is `ftj1.` with `kind: "collab"`, `p2p.id`, the relay once the endpoint is connected to
  one (it waits up to 5 s), and up to 8 addresses: the host's own hints first, then the bound
  addresses. `web` is not read yet.
- Incoming connections: at most 30 a minute and 20 at once, counted for everyone, since a relay
  hides where a connection comes from.
- Settings in the studio («Кімната» → «Зв'язок за ключем») and at `GET`/`PUT /api/p2p`.
- Checked: two servers on one machine, direct only (test `collab_key.rs` and two processes with
  two studios). **Not checked:** n0's relays (not reachable from the build machine), two machines
  behind different routers, path changes.
- Not built yet: app guests over T2, `fluxtuber relay`, the loopback Fluxer sign-in.

### 3.3 What T2 cannot do

- **Browser guests** need T1. iroh compiles to WASM in the browser, but there it reaches others
  only through a relay **[from the 1.0 post, details not checked]**, and the friend would still
  open a page served from somewhere reachable. Not worth it while T1 exists.
- **Fluxer sign-in** needs a redirect URI. With no public HTTPS on the host, use a **loopback
  redirect on the guest's own machine**: the host's Fluxer application registers
  `http://127.0.0.1:7881/fluxer/callback`; the host makes `state` and the PKCE verifier and sends
  only the challenge and the authorize URL to the guest's app over T2; the guest's app catches
  the code on 127.0.0.1:7881 and forwards `{code, state}` to the host over T2; the host redeems it
  with its client secret and verifier (DESIGN §5.2 otherwise unchanged). Needs checking: whether
  Fluxer accepts a loopback redirect with a fixed port (DESIGN §1 says "https or localhost/IP").
  DESIGN.md owns sign-in; this is the transport's request to it.

### 3.4 Why not only T2 or only T1

- Only T1 leaves a host behind CGNAT without a VPS with one choice: a third-party tunnel (D).
- Only T2 leaves out browser and phone guests.
- T2 is optional and late (after E3), behind the maintainer's yes for the new dependency. If the maintainer
  always has A or B, T2 is never built and nothing else in this file changes.

### 3.5 Every easy setup, with Caddy in front

The request: FluxTuber should be versatile: a VPS, WireGuard and other easy ways, not
only the home port; it is built around Caddy, which gets the certificate, and all helper scripts
target Caddy.

**Rule:** FluxTuber never terminates public TLS and never talks to ACME itself (DESIGN §4.2).
Caddy does certificates in every setup; FluxTuber's public listener stays on a private address
(`127.0.0.1:7879`, or the WireGuard address) and trusts forwarded headers only from the configured
proxy (`--trusted-proxy`).

| Setup | Who runs Caddy | How Caddy reaches FluxTuber | Extra software | Studio wizard gives | Stage |
|---|---|---|---|---|---|
| **A1 Home, public IPv4 + port forward** (the first setup built) | home PC | `127.0.0.1:7879` | none | Caddy block, router note: forward TCP 443 and 80 to the PC | E1, built first |
| **A2 Home, public IPv6** | home PC | `127.0.0.1:7879` | none | Caddy block, nftables rule for TCP 443/80 on IPv6, AAAA record note | E1 |
| **B1 VPS + WireGuard** (home dials the VPS, so it works behind CGNAT) | VPS | home's WireGuard address, e.g. `10.77.0.2:7879` | `wireguard-tools` on both | two `wg-quick` configs (home peer with `PersistentKeepalive = 25` **[gk]**), Caddy block for the VPS, dinit and OpenRC services | E1 |
| **B2 VPS + SSH reverse tunnel** (home dials the VPS) | VPS | VPS `127.0.0.1:7879`, forwarded by `ssh -N -R 127.0.0.1:7879:127.0.0.1:7879` | OpenSSH only | tunnel service (dinit/OpenRC, restarts on drop, `ServerAliveInterval`), Caddy block for the VPS, a key limited to forwarding (`restrict,port-forwarding,permitlisten=…` in `authorized_keys` **[gk]**) | E1 |
| **C FluxTuber on the VPS** (container from `packaging/container`) | VPS | `127.0.0.1:7879` (or the compose network) | none | compose file with Caddy as a second service | E1, needs remote admin later (DESIGN §4.1) |
| **D Same home network only** | nobody | — | none | the LAN address; app guests only (browsers need HTTPS for the mic) | E1 |
| **E UPnP port mapping** (opt-in button, warned) | home PC | `127.0.0.1:7879` | new small dependency (`igd-next` or `portmapper`, maintainer's yes) | maps 443/80 to the PC for the session, removes the mapping on exit | later |
| **B3 VPS + self-hosted tunnel tool** (`rathole` or `frp`, home dials the VPS) | VPS | VPS `127.0.0.1:7879`, forwarded by the tool | `rathole` (Rust) or `frp` on both | client/server configs with a shared token, services, Caddy block for the VPS | later, if B1/B2 are not enough |
| **F1 Cloudflare Tunnel** ("like SyrnykCast, many ways") — no port, no VPS, home dials Cloudflare | Cloudflare's edge (public certificate); home Caddy optional behind it | `cloudflared` → `127.0.0.1:7879` (or → home Caddy) | `cloudflared`, a free Cloudflare account, a domain on Cloudflare DNS | `cloudflared` config + dinit/OpenRC service, the token pasted by the maintainer into the service file (never into the studio or chat), warnings below | E1 |
| **F2 Cloudflare quick tunnel** (`trycloudflare.com`, no account) | Cloudflare's edge | `cloudflared tunnel --url http://127.0.0.1:7879` | `cloudflared` | one button «Тимчасова адреса для тесту»; the random address goes into the key's `web` field and changes on every start | E1, test only |
| **F3 Other hosted tunnels** (Tailscale Funnel, ngrok, playit.gg) | their edge | `127.0.0.1:7879` | their client | guide text only, marked "only if you already use it" | guide only |
| **G «За ключем»** (iroh, §3.2) | Caddy optional (own relay) | QUIC, no Caddy needed for app guests | `iroh` (maintainer's yes) | relay modes, `fluxtuber relay` | E3b |

**Cloudflare (F1, F2), honest limits:**

- Cloudflare's edge ends TLS, so Cloudflare can read everything that passes: invite tokens,
  frames, avatar uploads and, if voice goes through the room, the audio. FluxTuber's own
  end-to-end layer is not planned, so the wizard says this plainly and F1/F2 are off until the
  maintainer picks them. The `inst` check (§4) does not help here: whoever sits in the middle of the
  TLS can pass the host's signed welcome through and then read or change what follows. So with
  F1/F2 the maintainer trusts Cloudflare the way they trust their own Caddy.
- WebSockets work on every Cloudflare plan; Cloudflare closes a WebSocket after a stretch with no
  data and when it restarts its servers (Cloudflare docs, "Using Cloudflare with WebSockets",
  read 2026-12-18; the idle time is not given). FluxTuber already pings every few seconds and
  resumes (§5), so this only costs a short gap.
- Quick tunnels (F2): no account, random `*.trycloudflare.com` address, at most 200 requests in
  flight, no Server-Sent Events, no uptime promise, "testing and development only" (Cloudflare
  docs, "Quick Tunnels", read 2026-12-18). FluxTuber must not use SSE on any path a guest needs.
- Cloudflare's terms for large media through its network: **not checked**; a PNGTuber room is
  small frames plus avatars up to 16 MiB, not video, but read the current terms before the guide
  promises anything.
- `cloudflared` package in Artix/Arch repositories and its licence: **not checked** **[gk:
  Apache-2.0, packaged in Arch `extra`]**.

**Caddy helper** (`fluxtuber caddy` subcommand plus `packaging/caddy/fluxtuber-caddy.sh`, POSIX sh,
`shellcheck`-clean):

- `fluxtuber caddy snippet --domain tuber.example.org [--upstream 127.0.0.1:7879]` prints the site
  block; the studio has «Скопіювати для Caddy» with the same text:

  ```caddyfile
  tuber.example.org {
      encode zstd gzip
      reverse_proxy 127.0.0.1:7879
  }
  ```

  `reverse_proxy` passes WebSocket upgrades and sets `X-Forwarded-For/Proto` by itself **[gk]**; no
  `log` directive, so Caddy keeps no access log for this site and invite tokens in `/join/<tok>`
  never land on disk **[gk: Caddy logs requests only when `log` is set]**.
- `fluxtuber-caddy.sh install --domain … [--upstream …] [--dry-run]`: writes only its own file
  (`/etc/caddy/fluxtuber.caddy`), adds one `import fluxtuber.caddy` line to the Caddyfile after
  showing it and asking, keeps a dated backup of the Caddyfile, runs `caddy validate` and only then
  `caddy reload`; on a validation error it restores the backup and changes nothing. `uninstall`
  removes the file and the import line. It never edits other site blocks. It needs root, so the
  studio only **shows** the command (`doas`/`sudo` is the maintainer's choice); FluxTuber never runs it.
- Caddy's admin API (`localhost:2019`) is **not** used: a change made there is lost or fought over
  when the Caddyfile is reloaded **[gk]**, and a program that rewrites the maintainer's whole web server
  config is a bigger risk than one imported file.
- Certificates: Caddy's own automatic HTTPS (HTTP-01 on port 80 or TLS-ALPN on 443) **[gk]**; a
  wildcard certificate needs DNS-01 and a Caddy built with a DNS plugin (`xcaddy`) **[gk]**, not
  needed for one subdomain.
- Dynamic IP at home: the router's DDNS, `ddclient`, or a Caddy build with a dynamic-DNS plugin
  **[gk, not checked]**; FluxTuber ships no DDNS client of its own. B1/B2 avoid the problem: the
  VPS address is fixed and home dials out.
- WireGuard helper: `fluxtuber-wg.sh` makes the key pair **on each machine** (`wg genkey`), prints
  only the public key to paste into the other side, and writes `/etc/wireguard/fluxtuber.conf`;
  private keys never leave their machine and never pass through the studio or chat.
- iroh relay behind Caddy (only if G is built): `reverse_proxy` to the relay's HTTP port is
  expected to work because the relay starts as an HTTP/1.1 upgrade, but **not tested**; the
  fallback is the relay on its own port with its own certificate.
- Every script: `--dry-run`, a plain Ukrainian/English message per step, exit codes documented,
  and the matching manual steps in the guide for people who prefer typing them.

**Not checked:** `caddy`, `wireguard-tools`, `openssh` and `ddclient` package names and versions
against the Artix repositories (unreachable from this sandbox); check on a real Artix system before the
guide names them.

## 4. The invite key

One format for both transports, so the studio has one «Вставити запрошення» field.

### 4.1 Forms

| Form | Example | Where |
|---|---|---|
| Key (text) | `ftj1.eyJ2IjoxLCJuYW1lIjoi…` | copy into a Fluxer DM; paste into the studio |
| App link | `fluxtuber://join/ftj1.eyJ2…` | clickable in chat; the `.desktop` file declares `MimeType=x-scheme-handler/fluxtuber;` |
| Web link (T1 only) | `https://tuber.example.org/join/<tok>` (DESIGN §5.1) | browser guests; the page also shows the app key |
| QR | the app link | studio «Запросити» window |

`ftj1.` = version prefix; the rest is base64url without padding of a UTF-8 JSON object. No new
dependency (`serde_json`; base64url is 20 lines or an existing transitive crate made direct).

Opening a `fluxtuber://` link **never connects by itself**: it opens the studio's join window
with the host's name, fingerprint and «Приєднатися» button, so a link in a chat cannot silently
join a room.

### 4.2 Content

```json
{
  "v": 1,
  "kind": "collab",
  "name": "Кімната Олени",
  "inst": "ed25519:K2vH…",
  "tok": "Hq3Zp8wL1tYc0bN4sX9eRA",
  "exp": 1766145600,
  "web": "https://tuber.example.org",
  "p2p": {
    "id": "8f3c…(64 hex)",
    "relay": "https://relay.example.org",
    "addrs": ["203.0.113.7:7880", "[2001:db8::7]:7880", "tuber.duckdns.example:7880"]
  }
}
```

| Field | Meaning | Rules |
|---|---|---|
| `v` | format version | unknown → «Це запрошення з новішої версії FluxTuber» |
| `kind` | `"guest"` (member: DESIGN §5 pairing and Fluxer sign-in) or `"collab"` (instance link: DESIGN §7.2, the pasting app dials and links, §1.1) | unknown → refuse with a plain message; the token is checked against the same kind on the host |
| `name` | host's room name | display only, untrusted, ≤ 100 chars, shown in quotes |
| `inst` | instance public key (DESIGN §7.1) | the trust anchor: T1 checks it equals `/.well-known/fluxtuber` `key`; T2 checks the `welcome` binding (below) |
| `tok` | invite token: 128 random bits, base64url (22 chars), OS RNG | DESIGN §5.1: stored only as SHA-256 in `room.json`, compared in constant time, never logged |
| `exp` | expiry, Unix seconds | client shows «Запрошення протерміноване» before dialing; the **host** decides |
| `web` | T1 origin | optional; HTTPS only |
| `p2p.id` | host's iroh `EndpointId` | optional; T2 |
| `p2p.relay` | host's relay URL | optional; absent = direct only |
| `p2p.addrs` | direct address hints: `IP:port` or `name:port` | optional, ≤ 8; names are resolved by the app before dialing (iroh addresses are IPs), so a DDNS name survives the host's IP change |

At least one of `web` and `p2p` must be present. Size: about 250–400 characters, fine for chat
and a QR code.

**Single use, expiry, revocation** live on the host (DESIGN §5.1): uses (default 1), expiry
(default 24 h), «Відкликати» stops new sign-ins. The values in the key are hints for the client's
messages only.

**No signature on the invite, on purpose.** The danger with a key sent through a chat is that
someone swaps the whole key (another `inst`, another address). A signature by the host's key would
be swapped along with the key, so it adds nothing; what protects the guest is the channel the
key travels through (a Fluxer DM from a known friend) and the fingerprint shown before joining
(«Ключ кімнати A1B2-C3D4-E5F6-0789, як в Олени?»). The host keeps the state, so it needs no
signature to trust its own invites either. A short-lived signed form only makes sense if invites
are ever checked by a server that does not hold `room.json` (not planned).

**Binding the iroh key to the instance key (T2).** The iroh `EndpointId` is a separate key
(`iroh-key.json`, mode 600), not the instance key, so a TLS handshake key is never also an
application signing key. The host's first frame on T2, `welcome`, carries
`bind = sign(instance_key, "fluxtuber/iroh-bind/v1" || endpoint_id)`; the app checks it against
`inst`. Until `ed25519-dalek` arrives (DESIGN E4 asks for it), E3 over T2 trusts `p2p.id` from the
key directly; the key is the trust anchor either way.

### 4.3 From key to member

```text
guest app: parse key → show name + fingerprint → «Приєднатися»
  ├─ T1: GET <web>/.well-known/fluxtuber, check key == inst → DESIGN §5.3 pairing (browser sign-in)
  └─ T2: dial p2p.id (relay + addrs) under ALPN fluxtuber/room/1
         → welcome {bind} checked → pair {tok, device_name}
         → Fluxer sign-in by loopback redirect (§3.3) → host approval (DESIGN §5.4)
         → approved {device_token, member}
```

T1 first, then T2, when both are present; the app remembers which one worked and tries it first
next time. After approval the guest never needs the invite again: it reconnects with its
`device_token` (T1: `Authorization: Bearer`; T2: a `resume {device_token}` frame), and over T2 the
host also checks the guest's iroh `EndpointId` against the one recorded at pairing, so a stolen
token alone does not work there. Kicking a member (DESIGN §5.4) revokes the token, removes the
key from the relay allowlist and closes the connection.

## 5. Reconnects and changing addresses

Identity is the device token (and, on T2, the guest's key), never an IP, so a new IP is just a
new connection.

| Event | What happens |
|---|---|
| Guest's IP changes (Wi-Fi ↔ mobile, ISP reconnect, DHCP) | T2: iroh tries to keep the connection by moving to a new path (QUIC path migration/multipath); if it cannot, the connection ends. T1: the WebSocket ends. Either way the client reconnects with backoff 1, 2, 4 … 30 s, ±20 % jitter (`fluxtuber-link` already has backoff), first retry at once. |
| Connection ends while the guest was speaking | Host sets the person **silent at once** (no stuck open mouth), keeps the avatar on screen for a grace of 15 s, then applies the host's choice «Зник з кімнати»: keep silent (default) or hide. |
| Guest reconnects | `hello` + `resume {device_token, avatar_sha256, mute}`; host answers `welcome` and, if it lacks that avatar, `avatar_need`. `s` sequence numbers restart per connection (DESIGN §6.2 drops out-of-order only within one connection). |
| Host's IP changes | T1: guests re-resolve the DDNS name on reconnect. T2 with relay: the host re-registers at its home relay within seconds; guests keep dialing the same `EndpointId` and find it there. T2 direct only: guests re-resolve `name:port` hints; IP-only hints break, so the studio prefers a name when it has one and warns when it does not. |
| Host restarts | Members and tokens persist in `room.json`; every client reconnects by itself. |
| Relay down (T2) | Direct connections stay up; new connections that need the relay fail until it is back; the studio shows «Посередник недоступний». |
| Long outage (> 10 min) | Client keeps retrying every 30 s while the studio or server runs; the studio shows «Не можу достукатися до кімнати» with the last error in plain words. |

Keep-alive: T1 `ping` every 20 s and idle close after 45 s (DESIGN §6.2); T2 uses QUIC's own
keep-alive (NAT bindings stay open) **[behaviour of iroh's default keep-alive not measured]**.

## 6. The friend's avatar and settings reach the host by themselves

### 6.1 Who owns what

| Belongs to the guest (synced to the host) | Belongs to the host (never synced from the guest) |
|---|---|
| the `.fluxtuber` file (pictures, rig, chroma key in its manifest) | where the avatar stands, size, order, which scene, visible or not |
| display name | review: «Аватари гостей — після мого перегляду» (DESIGN §5.5) |
| mute, speaking and level (DESIGN §6.1) | redeem rules and targets |
| later: current expression and toggles (PLAN Stage B) | per-person delay, «показувати у з'єднаних кімнатах» for the host's own people |
| mic tuning stays on the guest's device, never sent | |

No hotkeys or redeem settings travel with an avatar (PLAN §3.3).

### 6.2 Sync by hash

1. The guest picks «Мій аватар у кімнатах» in their studio (default: the avatar they use on their
   own stream). Whenever that file is saved, the client computes its SHA-256.
2. Client → host: `avatar_offer {sha256, size}` (new frame, add to DESIGN §6.2) on connect and on
   every change, at most once per 30 s.
3. Host: if it already has that hash for this member → `avatar {sha256, state}` at once (no
   upload). Else → `avatar_need {sha256}`, or `avatar {state: rejected, reason: too_big}` when
   `size` exceeds the host's cap (default 16 MiB, never above the format's 64 MiB).
4. Upload. T1: `PUT /guest/avatar/<sha256>` with `application/x-fluxtuber` (DESIGN's `PUT
   /guest/avatar` with the hash in the path, so a repeat is a cheap 204). T2: a unidirectional
   stream: one JSON line `{sha256, size}`, then the bytes.
5. Host checks length, SHA-256 and reads the file with the `fluxtuber-format` hostile-input
   reader (all its limits) before storing it in `guests/<member>/<sha256>.fluxtuber`; then the
   review rule of DESIGN §5.5 applies. Keeps the current and two previous versions; older ones
   are deleted after 7 days.
6. A transfer cut by a reconnect starts again from zero (≤ 16 MiB by default); resumable
   uploads only if measurements show it matters.

The host does nothing for a friend's model: no import, no setup. Its only optional step is the
review click.

## 7. Security (transport part)

DESIGN.md §8 holds the full threat model. The transport adds:

- **Guest never listens.** The guest's FluxTuber opens no port for rooms; its local API stays on
  `127.0.0.1` as today.
- **The room endpoint is not the API.** T2's ALPN handler speaks only the member/fed frames; no
  route of the local HTTP API is reachable through it. Same idea as DESIGN §4.1's separate
  router; a test asserts it.
- **Hostile peers.** Frame size ≤ 1 KiB, unknown frames close the connection, per-member rate
  limits from DESIGN §6.2, avatar bytes counted against `size` while reading, at most 3
  connections per member, at most 20 unauthenticated connections at once and a per-source-IP
  limit on failed `pair` attempts (10 per 10 min).
- **Token handling.** `tok` and `device_token` only travel inside TLS (T1) or iroh's QUIC TLS
  (T2), never in a URL that reaches logs (T1 web link: masked in the request log, DESIGN §5.1).
- **Privacy of addresses.** A direct T2 connection shows the guest's IP to the host and the
  host's to the guest, as any direct connection does; through a relay only the relay operator
  sees both. The studio says this in one line under «Як до мене достукатися». Forcing relay-only
  to hide IPs between members: later, if asked **[iroh option not checked]**.
- **Third parties off by default, except n0's relays** (the maintainer chose them on by default
  on 2026-12-26). No n0 DNS/pkarr, no UPnP, no third-party
  tunnel, no "what is my IP" service unless the host switches it on. The reachability check
  (§8) uses only the host's own relay or a member's report.
- New dependency (`iroh`) only after the maintainer's yes, a licence check (MIT OR Apache-2.0,
  compatible with the project's Apache-2.0; its README notes parts derived from Tailscale under
  BSD-3, file `LICENSE-BSD3`, to be listed in `THIRD-PARTY-NOTICES.md`) and a supply-chain pass
  (`supply-chain-risk-auditor`). Pinned with `=` like every other dependency.

## 8. The studio side

«Кімната» → «Як до мене достукатися» (beginner path first, «Вручну» for the rest):

1. «Перевірити» runs what can be known without outside services: listeners up, public name
   configured, own relay reachable; with T2 and a relay, iroh's net report gives a public
   address, whether UDP works and whether the NAT maps per destination (`Report::udp_v4`,
   `global_v4`, `mapping_varies_by_dest()`), turned into plain words: «Друзі зможуть підключитися
   напряму» / «Лише через посередника».
2. The real test is a friend: the first connected member's client reports which path it used
   (direct or relay, T1 or T2), shown next to their name.
3. The guide offers «Перевір з телефону через мобільний інтернет: відкрий <web>/api/health» for T1.

## 9. Resource cost [est, measure in each stage]

- T1: one WebSocket per member device; levels at ≤ 10 frames/s of < 100 bytes → under 1 KB/s per
  speaking member. No new threads.
- T2: one iroh endpoint per server (one UDP socket, one relay connection if a relay is set);
  idle memory a few MB **[est, not measured]**; same traffic as T1 plus QUIC overhead.
- Own relay on a VPS: forwards only what cannot go direct; for one room of a few friends the
  load is negligible **[est]**.
- Build: T2 adds roughly 200 crates by lockfile names (upper bound, the iroh lockfile includes
  test-only crates; measure with `cargo tree` on a branch) and some build time; the binary grows
  **[not measured]**.

## 10. Code layout (suggestion)

| Where | What |
|---|---|
| `crates/fluxtuber-room` (new, no I/O) | invite key parse/format (`ftj1.`), frame types shared with DESIGN §6.2/§7.3, avatar offer/need state machine, reconnect/grace timers as pure functions; property tests (key round-trip, junk input never panics, `cargo-fuzz` target for the key parser) |
| `fluxtuber-server/src/room_ws.rs` | T1 server side (DESIGN §4.1 public router) |
| `fluxtuber-server/src/member_link.rs` | client side of both transports behind one `trait Transport { connect, send, recv }` |
| `fluxtuber-server/src/room_p2p.rs` (feature `p2p`, off until approved) | T2: iroh endpoint, ALPN handler, relay settings |
| `fluxtuber-server` subcommand `relay` (feature `relay`) | embedded `iroh-relay` server with allowlist |
| `fluxtuber-studio` | «Приєднатися до кімнати» (paste key, fingerprint, status, path used), «Як до мене достукатися» |
| `packaging` | `.desktop` `MimeType=x-scheme-handler/fluxtuber;`; container and dinit/OpenRC service for `fluxtuber relay` |

## 11. Stages, fitting DESIGN.md §11

| DESIGN stage | Transport work here |
|---|---|
| E1 | T1 only: setups A1, A2, B1, B2, C, D, F1, F2 of §3.5 with their wizard pages, `fluxtuber caddy` snippet, `fluxtuber-caddy.sh`, `fluxtuber-wg.sh`, tunnel services (dinit, OpenRC), guides; A1 built and tested first (maintainer's own setup); DDNS note, `/api/health` check from outside, `ftj1.` key generated with `web` + `inst` + `tok` alongside the web link |
| E2 | nothing new (browser over T1) |
| E3 | app client over T1: key paste, `fluxtuber://` handler, reconnect and grace (§5), avatar sync by hash (§6) |
| **E3b (new, optional, maintainer's yes)** | T2: `p2p` feature with iroh, relay modes, `fluxtuber relay`, loopback Fluxer sign-in (§3.3), studio reachability page (§8) |
| E4 | collabs over T1, and over T2 if E3b exists: the less reachable side dials (DESIGN §7.3); with T2 both can be unreachable as long as one relay serves them. **The maintainer's main case (§1.1)**: a `kind: "collab"` key pasted into a friend's non-self-hosted app; the collab key replaces DESIGN §7.2's `https://…/fed/invite/<token>` link for app users (the web link stays for hosts that have one) |

## 12. Open questions for the maintainer (one at a time, when the stage needs them)

1. ~~E1: does the home connection have a «біла» (public) IP and can ports be forwarded, or is a VPS
   the usual place?~~ **Decided 2026-12-18: the first target is a home PC with a public IP and an open port.** So
   setup A (home PC, port forward, DDNS or own domain, the host's Caddy in front of the public
   listener on `127.0.0.1:7879`) comes first in E1 and its guide; the port to open is the one
   Caddy serves HTTPS on (TCP 443, and 80 for the certificate check), so a Caddy that already
   answers from outside needs only a new site block and no new port. **Update 10:33:** the maintainer
   wants every easy setup supported too (§3.5); A1 is still built and tested first.
2. E3b: build the «за ключем без домену» mode with the new `iroh` dependency? Recommended: yes,
   after E3 works over T1, because it is the only way for a host with neither a port nor a VPS.
   Asked 2026-12-18 10:3x.
4. E: UPnP button (setup E) with a small new dependency: ask when that stage comes.
5. Update: many ways, like SyrnykCast, Cloudflare named. Added F1 (Cloudflare
   Tunnel, supported in E1), F2 (quick tunnel for tests), B3 (rathole/frp on own VPS, later).
3. Answered 2026-12-26: n0's public relays are offered and on by default, with the line that
   a relay sees IP addresses but not what is sent.

## 13. Not checked

- Nothing was built or run. iroh facts come from the 1.7.0 crate source and n0's own pages;
  hole-punching success on the maintainer's or a friend's network is unknown until a real test.
- Whether iroh keeps a connection across a client's IP change in practice (path migration) and
  how fast: test in E3b by switching a laptop between Wi-Fi and a phone hotspot.
- The stock `iroh-relay` config keys for access control were read from `src/main.rs`, not run.
- Fluxer accepting a loopback redirect URI with a fixed port (§3.3).
- Packages on Artix (WireGuard tools, Caddy) for the guides: not checked against Artix repos from
  this sandbox (it cannot reach them).
- All figures in §9 are estimates.
