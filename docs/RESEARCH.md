# Research journal

Facts this project depends on, each with its source and the date it was checked. "Not verified"
marks what comes from general knowledge only.

## 1. Fluxer (checked 2026-12-17 in the Fluxer source code and docs.fluxer.com)

- Fluxer is a chat platform with voice channels, AGPL-3.0 (do not copy its code).
- Voice runs on **LiveKit** (an SFU). The gateway command *Voice State Update* (op 4) joins or
  moves a voice connection; the server answers with `VOICE_SERVER_UPDATE` carrying `endpoint`,
  `token`, `connection_id`, `guild_id`, `channel_id`, optional `e2ee_key` and optional `room`
  (`fluxer_app/src/features/voice/events/VoiceServerUpdate.ts`).
- Some calls use a **P2P mesh** instead of LiveKit (`p2p: true`, ICE servers only). FluxTuber
  cannot watch those calls at first.
- LiveKit room names are `guild_{guild_id}_channel_{channel_id}` or `dm_channel_{id}`;
  participant identity is `user_{user_id}_{connection_id}`, so the Fluxer user ID can be read
  from the identity.
- **The gateway has no "speaking" event.** `VOICE_STATE_UPDATE` carries mute/deaf flags only.
- OAuth2: `GET /v1/oauth2/authorize`, `POST /v1/oauth2/token`, PKCE S256; scopes
  `identify`, `email`, `guilds`, `connections`, `bot` (`fluxer_common/.../OAuth2Constants.ts`).
  `GET /v1/users/@me` needs `identify`.
- Bots can join guild voice (crate `fluxer-rust` 0.2.0, Apache-2.0, `examples/voice.rs`).
- API base is discovered at `/.well-known/fluxer`.

### Gateway and bots (checked 2026-12-17 in `fluxer_docs/.../gateway/*.md`, `authentication.md`, `http-api/oauth2.mdx`, `http-api/instance.mdx`)

- Discovery: `GET /.well-known/fluxer` gives `endpoints.gateway` (ws/wss) and `endpoints.webapp`.
  The official client tries origin, origin+path, then origin `/api`, and never follows redirects.
  Connect with `?v=1&encoding=json`.
- A bot token has the form `<application_id>.<secret>` and is shown once. HTTP uses
  `Bot <token>`; Identify sends the raw token. Rotating the token ends its gateway sessions.
- Opcodes: 0 dispatch, 1 heartbeat (both ways, answer a server heartbeat at once), 2 identify,
  4 voice state update, 6 resume, 7 reconnect, 9 invalid session, 10 hello, 11 ack,
  12 gateway error. Close 4004 = bad token (stop), 4007 invalid seq, 4011 sharding, 4012 version.
- A bot gets its guilds as unavailable in READY, then GUILD_CREATE with `voice_states`,
  `channels` and `properties.name`.
- Op 4 with `channel_id` and no `connection_id` opens a new voice connection; with one it moves
  it; `channel_id: null` plus `connection_id` leaves. A refused join answers op 12
  `{code, message}` (VOICE_PERMISSION_DENIED, VOICE_CHANNEL_FULL, VOICE_TOKEN_FAILED, ...).
  `VOICE_STATE_UPDATE.version` only goes up.
- Adding a bot to a community: the web app's page `/oauth2/authorize?client_id=<application_id>&scope=bot&permissions=<integer>`
  (the developer page has an "Authorize URL" builder). FluxTuber needs VIEW_CHANNEL + CONNECT =
  1049600. The `bot` scope always shows the consent screen. There is no local RPC and no OAuth
  scope that lets an app read a user's own voice state, so a bot is the only way in.

### Instances and federation (checked 2026-12-18 in the Fluxer source at commit 694cab86 and `fluxer_docs`)

- Self-hosting is real and documented (`operator/*.mdx`): one instance is one `fluxerd`
  supervisor on **its own domain**; several instances on one machine each need their own
  domain, data and voice ports (`operator/multiple-instances.mdx`).
- **No federation exists.** The word appears nowhere in the source or the docs apart from a
  JavaScript build plugin. Instances do not talk to each other; an account lives on one
  instance. The official mobile apps reach self-hosted instances' notifications only through a
  push relay at push.fluxer.com.
- **Snowflakes are unique only within the instance that issued them** (`snowflakes.md`), and
  every instance uses the same epoch. So `123` on two instances can be two different people.
- Clients must find base URLs with `GET /.well-known/fluxer` and must not hard-code Fluxer
  domains (`index.mdx`). The discovery object has `endpoints`, `version`, `features` and more,
  but no stable instance name or public key, so the instance's **host** is the only identity.
- The official instance today: web app and API under `fluxer.app` (`web.fluxer.app`,
  `api.fluxer.app`), the website and docs under `fluxer.com`.

## 2. LiveKit (checked 2026-12-17 in livekit/livekit `pkg/rtc/participant_signal.go`)

- The SFU sends *speaker updates* only to a participant that has joined **and is subscribed to
  the speaker's audio**. A signalling-only client gets nothing. So a watcher must really
  subscribe over WebRTC.
- The Rust `livekit` crate 0.13.0 (Apache-2.0) needs prebuilt libwebrtc; its build script
  demands **clang 21 or newer** (failed here with clang 18). Possible on a current Arch/Artix,
  heavy for Docker. Decision: watch speakers from the OBS page with the official JavaScript
  client instead (ARCHITECTURE §3), keep the Rust crate as a later option.

## 3. PNGTuber Remix (checked 2026-12-17, github.com/MudkipWorld/PNGTuber-Remix)

- Godot 4 program. **Licence forbids commercial use and use "as a part of service" without
  permission**: we must not copy its code or ship its demo models. Importer is written from our
  own understanding of the file.
- `.pngRemix` = 4-byte length + Godot `Variant` binary (`store_var(full_objects=true)`) of a
  Dictionary: `version`, `sprites_array`, `settings_dict`, `input_array`,
  `image_manager_data`. Each sprite has `sprite_id`, `parent_id` (0 = root), `image_id`, and
  `states[]` with `position`, `offset`, `rotation`, `scale`, `z_index`, `visible`,
  `open_eyes`/`should_blink`, `open_mouth`/`should_talk`, wobble (`xAmp`, `xFrq`, `yAmp`,
  `yFrq`) and many more. Pictures are PNG bytes in `image_manager_data[].runtime_texture`.
- Godot's Variant encoding is documented by its `marshalls.cpp` (MIT). A throw-away Python
  decoder read the demo model *PickleModel* (39 sprites, 3 states) correctly.
- Learned while writing the importer (2026-12-17, from the demo models and the format itself):
  - **`sprite_id` repeats** in real files (copied sprites; *PicklesModelJoypad* has one id four
    times). Sprites are told apart by their place in `sprites_array`; children hang from the
    first sprite with their `parent_id`.
  - A child's origin is `parent.offset + child.position`; the pivot of a picture is
    `(w/2 - offset.x, h/2 - offset.y)`. `rotation` is radians, clockwise; `z_index` adds up down
    the tree; a hidden sprite hides its whole subtree.
  - `flipped_h`/`flipped_v` mirror only the picture around its centre (our `flip_x`/`flip_y`);
    `flip_sprite_h/v` in a state also mirrors children (not carried over, warned).
  - Wobble frequency is per frame: Hz = `xFrq / 2π`, times 60 when `settings_dict.should_delta`
    is false.
  - Bounce comes from `settings_dict.states[0]`: `current_mo_anim = "Bouncy"` with
    `bounce_energy` E and `bounce_gravity` g, so height = E²/2g and time = 2E/g.
  - State 0 is the avatar as drawn. Since 2026-12-21 the other states become expressions
    named `state-2`, `state-3`… that carry which parts show (`visible` per state) and, since
    2026-12-28, where a part sits and how far it is turned (`moves`: the change of `position` plus
    `offset`, and of `rotation`); their pictures and motion are not carried over. Since 2026-12-23 sprite sheets (`hframes` × `vframes`, frame order left to right, then down)
    become FluxTuber sheets, played at `animation_speed` frames a second, once with `one_shot`,
    or standing on `frame` with `non_animated_sheet`; frames that follow the mouse stand on the
    first frame with a warning. An `advanced_lipsync` mouth (2026-12-28, read from Remix's
    `sprite_object.gd` and the godot-lip-sync `phonemes.gd` it ships) is one strip that Remix
    always cuts into 14 frames, whatever `hframes` says: frame N for phoneme N (tS, s, t, e, v,
    I, O, b, r, u, A, g, l) and frame 13 while silent. It becomes a closed mouth on frame 13 and
    vowel mouths on frames 10 (a), 5 (i), 9 (u), 3 (e) and 6 (o); the consonant frames are left
    out with a warning. A lip sync mouth that only shows while talking or silent, or has parts
    hanging from it, stands on frame 13 with a warning. A `rainbow` sprite
    turns its hue by `rainbow_speed` of a round each second (multiplying a pure colour); it
    becomes `rainbow_ms`, given to its children too unless `rainbow_self` is set. `tint`
    multiplies a sprite's own picture and `colored` the sprite and its children (with alpha);
    both become the part's `tint` and `opacity`. `blend_mode` Add and Multiply are kept; Subtract,
    Burn, HardMix and Cursed are drawn normally with a warning. A state's `should_squish` with
    `squish_amount` a squashes the whole avatar on each blink (height 1/a, then a, then 1); it
    becomes `squish_on_blink` = a − 1 (or 1/a − 1 below one). `should_rotate` adds
    `should_rot_speed` radians to the turn every drawn frame; at Remix's usual 60 frames a second
    it becomes a `spin`. `WiggleApp` tails are
    simplified with a warning. The five demo models convert; renders of *PickleModel* and
    *PicklesModelJoypad* matched Remix's layout by eye.

## 4. RahiTuber (checked 2026-12-17, github.com/ThomasR95/rahituber)

- C++/SFML. Licence is BSD-style with an advertising clause; we credit it and write our own
  importer.
- Save file is XML: root `<Config>`, `<layers>` of `<layer>` with attributes for position,
  scale, rotation, talk threshold, blink, bounce (`bounceType` 0 none / 1 loudness / 2
  regular), breathing, scream, motion parent, pivot, folders. Pictures per layer are child
  elements `IdleSprite`, `TalkSprite`, `BlinkSprite`, `TalkBlinkSprite`, `ScreamSprite` and
  phoneme sprites (`Open`, `Wide`, `Sibilance`, `Plosive`, `Narrow` and their `…Scream`), each
  with `path`, tint and offsets. Paths may be absolute or relative to the XML file.
- Learned while writing the importer (2026-12-17, from the RahiTuber source, not from real save
  files: none were at hand):
  - `posX`/`posY` count from the window centre, `rot` is degrees clockwise, `pivotX/Y` is a
    fraction of the idle picture (default 0.5). A picture's origin is
    `0.5·size + idleOffset + (pivot − 0.5)·idleSize`.
  - The first `<layer>` is drawn on top. Folders (`isFolder`) add their position and rotation
    and multiply scale into `inFolder` layers.
  - `bounceType` 0 none, 1 loudness, 2 regular, 3 once; defaults `bounceHeight` 80,
    `bounceTime` 0.333 s, `blinkTime` 6 s, `blinkDur` 0.2 s.
  - "Optimised" pictures are cropped in place, so the file at `path` is already the cropped one.
  - Pictures are matched by file name only (lower case), because saved paths point into the
    author's own folders.
  - Not carried over (warned): `motionParent` physics, mirroring, uneven stretch, scream and
    phoneme mouths.
  - States (2026-12-23, from the RahiTuber source): `<Config><hotkeys><hotkey name enabled
    activeType …>` with `<state id=LAYER state=…>` (0 hide, 1 show, 2 no change; old files write
    `visible=`) and `<tagState tagId=TAG state=…>`. A layer lists tags in
    `<TagList><Tag visible=START>name</Tag></TagList>`, and shows only when it, its folder and
    all its tags show. The importer works out which layers each state brings in and takes away:
    a state that only brings in hidden layers becomes a toggle, any other an expression. Key,
    held or timed switching, schedules and permanent states are not carried over; FluxTuber
    switches through its own keys, rewards and API.
  - Sprite sheets (2026-12-23, from the RahiTuber source): a picture element holds
    `<anim gridX gridY frameW frameH fps fCount loop/>`; older files keep it on the layer as
    `<idleAnim>`, `<talkAnim>`, `<blinkAnim>`, `<talkBlinkAnim>`, `<screamAnim>`. FluxTuber plays
    the grid at `fps`, once when `loop` is false; a grid that `fCount` does not fill stands on its
    first frame (warned), because the empty cells would flash. Placement counts one frame.
  - Breathing (2026-12-23, from the RahiTuber source): with `breathing` on, a layer rises from
    rest to full and back every `breathTime` seconds (default 4), growing by `breathScaleX/Y`
    (0.1) and moving by `breathMoveX`/`breathHeight` (0/30 px). FluxTuber breathes about the
    middle, so this becomes a `breathe` of half the growth and a sway of half the distance at the
    same pace. `breathRotation`, breath tints and "stop while talking" are not carried over.
  - Picture tints: `<tint r g b a/>` (0 to 1) inside a picture element, or `<idleTint>`,
    `<talkTint>`… on the layer in older files. They become the part's `tint` and `opacity`.

## 4b. PNGTuber Plus saves (2026-12-22, from real `.save` files)

- A save is one JSON object; each value is a sprite: `identification` and `parentId` (`null` at
  the top), `imageData` (base64 PNG; `path` only names it), `pos` and `offset` as Godot text
  `Vector2(x, y)`, `zindex`, `showTalk` and `showBlink` (0 always, 1 silent / eyes open, 2
  talking / blinking), `costumeLayers` (text list of ten 0/1, one per costume), sway
  `xAmp`/`xFrq`/`yAmp`/`yFrq` counted in frames, physics (`drag`, `rotDrag`, `stretchAmount`,
  `rLimitMin`/`rLimitMax`), `frames`/`animSpeed` for sprite sheets, `clipped`, `ignoreBounce`.
- The real saves seen had only top-level sprites, full-canvas pictures and `pos = -offset` for
  parts that turn about a point (hair, ribbons), so the picture's centre is `pos + offset` and the
  turning point is the sprite's origin. The importer (`fluxtuber-import::pngtuber_plus`) follows
  that, and hangs nested sprites from their parent's origin; nested sprites were checked only on
  our own test file. Sprite sheets (`frames` pictures side by side) become FluxTuber sheets: with
  `animSpeed` 0 they stand on the first frame, otherwise one frame lasts `360 / animSpeed`
  ticks of 60 a second, counted in whole ticks (2026-12-23, read from how PNGTuber Remix opens
  such saves). Physics comes along as `drag` (since 2026-12-28 also a sprite with `drag` 1 or less that turns or stretches by its speed, as a `drag` that stays; the speed taken the way Remix reads Plus saves, `movements.gd`), clipping too, costumes 2 to 10 become
  expressions `costume-2`… The whole-avatar bounce lives in the program's settings, not in the
  save, so imports get FluxTuber's usual jump.

## 5. SyrnykCast and Twitch

### SyrnykCast (checked 2026-12-17 in its source, `crates/syrnykcast/src/http/rewards.rs`)

- Pairing: `POST /api/v1/app/pair {name}` → `{id, secret, code, expires_in_ms, approve_path:
  "/admin#rewards", local_admin_url}`; `403 {code: "pairing_closed"}` while the owner has not
  opened pairing (6 requests a minute). `POST /api/v1/app/pair/collect {id, secret}` →
  `{status: waiting | approved + token | denied | gone}` (60 a minute). The token starts `sca_`.
- Every app call carries `Authorization: Bearer sca_…` (never a cookie): `GET whoami`
  (`site_name`), `GET redemptions?status&limit`, `PUT redemptions/{id} {status}`.
- Socket `/api/v1/app/events`: frames tagged `t`: `hello`, `redemption {redemption: {id,
  reward_id, reward_title, color, person_id, display_name, input, cost, status, created_at,
  updated_at}}` (times in Unix ms), `redemption_status`, `rewards_changed`. The server pings
  every 25 s and closes on lag; the program reloads the queue after reconnecting.
- FluxTuber replays unfulfilled redemptions younger than two minutes after a (re)connect; the
  dispatcher drops repeats by id.

### Twitch (dev.twitch.tv, fetched 2026-12-17)

- Device Code Grant Flow (public client, no secret): `POST id.twitch.tv/oauth2/device`
  (`client_id`, `scopes`) → `device_code, user_code, verification_uri, expires_in (1800),
  interval`. Poll `POST /oauth2/token` with `grant_type=urn:ietf:params:oauth:grant-type:device_code`;
  while waiting: `400 {"message":"authorization_pending"}`; a used code: `invalid device code`.
  The reference table names the field `scopes`, the example `scope`: FluxTuber sends both.
- Refresh: `grant_type=refresh_token`, no secret for public clients; public refresh tokens last
  30 days and each refresh returns a new one; reuse gives `400 Invalid refresh token`.
  Access tokens last about 4 hours. `GET /oauth2/validate` with `Authorization: OAuth <token>`
  gives `user_id` and `login` (general knowledge, not re-checked).
- EventSub socket `wss://eventsub.wss.twitch.tv/ws?keepalive_timeout_seconds=10..600`. Messages
  have `metadata {message_id, message_type, subscription_type}` and `payload`. Subscribe within
  10 s of `session_welcome` via `POST api.twitch.tv/helix/eventsub/subscriptions` with
  `transport {method: websocket, session_id}`, `Authorization: Bearer` and `Client-Id`.
  No event or keepalive within the keepalive time means reconnect and subscribe again.
  `session_reconnect` gives `reconnect_url`; subscriptions move with it. `revocation` carries
  `user_removed`, `authorization_revoked` or `version_removed`. Limits: 3 sockets, total cost 10.
- Other events (EventSub reference, channel page, fetched 2026-12-24): `channel.follow` version 2,
  condition `broadcaster_user_id` and `moderator_user_id`, scope `moderator:read:followers`,
  event `user_name`; `channel.subscribe` v1, scope `channel:read:subscriptions`, event `tier`,
  `is_gift`; `channel.subscription.gift` v1, same scope, event `total`, `is_anonymous` (user
  fields null then); `channel.cheer` v1, scope `bits:read`, event `bits`, `message`,
  `is_anonymous`; `channel.raid` v1, condition exactly one of `from_broadcaster_user_id` or
  `to_broadcaster_user_id`, no scope, event `from_broadcaster_user_name`, `viewers`.
  FluxTuber asks at sign-in only for the scopes its rules need, and counts a gifted
  subscription once, by the gift. The token answer's `scope` list is kept with the tokens.
- `channel.channel_points_custom_reward_redemption.add` version `1`, condition
  `broadcaster_user_id`, scope `channel:read:redemptions`; event fields `id, user_name,
  user_input, status, reward {id, title, cost, prompt}`.

## 6. Packaging and autostart (2026-12-17)

- XDG autostart: desktops start `$XDG_CONFIG_HOME/autostart/*.desktop` (default
  `~/.config/autostart`) at login (freedesktop.org Desktop Application Autostart Specification).
  This does not depend on the init system, which matters on Artix (dinit, OpenRC, runit, s6).
  `Exec` rules (Desktop Entry Specification 1.5, "The Exec key"): an argument with a reserved
  character is put in double quotes; inside quotes `"`, `` ` ``, `$` and `\` take a backslash;
  the value is a string, so every backslash is then written twice; `%%` is a literal `%`, and
  field codes inside quotes are undefined, so FluxTuber refuses a `%` in a quoted argument.
  General knowledge of the specs, not re-fetched (freedesktop.org was not reachable from the build
  sandbox).
- aws-lc-sys 0.48 (TLS for redeems) builds with the `cc` crate on x86_64 and aarch64 Linux with
  pre-generated bindings; cmake is only a fallback (read in its `builder/main.rs`). Checked: the
  release build succeeds in `rust:1-slim-trixie`, which has no cmake.
- reqwest's `rustls` feature uses rustls-platform-verifier, which reads the system certificate
  list (`/etc/ssl/certs/ca-certificates.crt` on Debian), so the container image needs that file.
- Arch Rust packaging guidelines: `cargo fetch --locked` in `prepare()`, `--frozen` afterwards,
  `RUSTUP_TOOLCHAIN=stable`. In Arch, `rust` provides `cargo`. Package names were **not** checked
  against the Artix repositories: packages.artixlinux.org and the Artix mirrors were not reachable
  from the build sandbox.
