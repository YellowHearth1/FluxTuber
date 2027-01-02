# FluxTuber as a standalone PNGTuber app: research and staged plan

_Written 2026-12-18. A study and a staged plan; the code follows it stage by stage._

## Коротко українською

FluxTuber стає окремою програмою для PNGTubing — і самому, і з друзями — а Fluxer лише одне з
джерел голосу. Чого FluxTuber ще не вміє: власний мікрофон, вирази/костюми з гарячими клавішами, фонеми (форми рота), крик,
анімовані спрайт-листи, фізика й хвости, стеження за мишкою чи геймпадом, кидання предметів
у аватар, API для Stream Deck. План — вісім етапів, від «стрімлю сам без Fluxer» до складних
моделей з фізикою. Глядачі зможуть впливати і на аватар стрімера, і на аватари друзів
(з дозволу друга, якщо ефект іде на його власний стрім).

## 1. Sources

| Source | How studied | Licence (what we may do) |
|---|---|---|
| RahiTuber files, `github.com/ThomasR95/rahituber`, HEAD of 2026-12-18 | its source, read only to learn the layer file format FluxTuber imports | BSD with an advertising clause: read, credit, never copy |
| PNGTuber Remix files, `github.com/MudkipWorld/PNGTuber-Remix`, HEAD of 2026-12-18 | its source and `OnlineDoc/*.md`, read only to learn the `.pngRemix` format FluxTuber imports | custom licence that restricts commercial use and use "as part of a service": read only, never copy, never ship its models |
| FluxTuber at the time of writing | `docs/REQUIREMENTS.md`, `docs/RESEARCH.md`, `docs/FORMAT.md`, `docs/ARCHITECTURE.md`, `fluxtuber-redeems/src/{rules,effect}.rs`, `assets/overlay.js` | ours |

General knowledge (marked **[gk]** below) was not re-checked.

## 2. What FluxTuber still needs

✔ have, ◐ partly, ✘ missing.

| Feature | FluxTuber |
|---|---|
| Own microphone for one's own avatar | ✔ (the browser page `/mic`, and the microphone inside the program on the «Мікрофон» page) |
| Push-to-talk, close delay, noise gate | ✔ (threshold and hold time on `/mic`, mute with M; push-to-talk with a button on the page or a hotkey through `POST /api/people/{id}/mic`) |
| 2–4 frame avatars | ✔ |
| Layered rigs: parent tree, pivot, z, wobble, blink, mouth | ✔ |
| Several **expressions / states** with hotkeys | ✔ (studio buttons, the «Пульт» page with tiles and key combinations the streamer sets, also outside the window on X11 and as commands for the compositor's hotkeys on Wayland; rewards; local API) |
| Part **toggles / assets / costumes** (hat on, cycles, held) | ✔ (toggles with groups, one button round a group or the expressions, held through the local API or a key on the «Пульт» page; costumes as effects) |
| Scream picture by loudness | ✔ (scream level and shake, from the microphone and, since 2026-12-29, from each speaker in Fluxer voice where the channel is not end-to-end encrypted; Remix, Plus and RahiTuber scream pictures come along) |
| **Phoneme mouths** | ◐ (mouths for the vowels a, i, u, e, o, heard by the browser microphone page and the microphone inside the program, with its own calibration for the streamer's voice; RahiTuber's mouths for sounds and layers named "mouth a" come along; from Fluxer voice too since 2026-12-28, heard in each speaker's sound where the channel is not end-to-end encrypted (tried with a LiveKit server of our own, also the whole way with a pretend Fluxer whose bot joins it, not yet with a real Fluxer instance); no consonant mouths, and Remix's advanced lip sync mouths come in as vowel mouths (since 2026-12-28; their consonant frames are left out)) |
| Bounce types (loudness, rhythm, once, on state change) | ✔ |
| Idle breathing, constant spin, squish on blink | ✔ |
| GIF/APNG/WebP play modes, sprite sheets, frozen frame | ✔ (`gif=` in the overlay link; sprite sheets loop, play once or stand on a frame) |
| Tint, blend modes, rainbow, fade in/out | ✔ (tint, rainbow, opacity, blend modes multiply, screen, add, overlay, cross-fade `fade=`, effects that fade the avatar or a part) |
| Clip masks | ◐ (a part can show only on its parent's picture, also from Plus, Remix and PSD clipping layers and Krita's Inherit Alpha; the window cuts it too since 2026-12-27) |
| Drag / spring / stretch physics, motion parent | ◐ (parts trail behind, stretch, turn and spring, also from Plus, Remix and RahiTuber; turning and stretching by speed without trailing, since 2026-12-28 (part `drag.stay`, also from Plus and Remix sprites with no drag); no copying another layer's turning and size) |
| Appendages (tails, hair, ropes) | ◐ (a part can bend along its length, swing, sag and wag in OBS; the window draws its curl, sag and wag, only the swing as the avatar moves is OBS's; Remix appendages come in as parts that bend, with their joints, curl and wag) |
| Follow mouse / keyboard / gamepad | ◐ (part `look` follows the mouse pointer on X11, the head or the eyes; W A S D and the arrow keys on X11, or a gamepad's left stick on X11 and Wayland alike, since 2026-12-28; Remix parts that follow the mouse, the tracker, the left stick, W A S D or the arrows come along) |
| Face tracking (OpenSeeFace) | ◐ (OpenSeeFace over UDP, or FluxTuber itself with OpenSeeFace's models on a V4L2 camera: blink, mouth, lean and tilt, and the eyes' look for own tracking; any camera, also OBS's virtual camera; not yet tried with a real camera) |
| Normal-map light, meshes | ✘ |
| Thrown objects hitting the avatar with physics | ◐ (tomato, bonk as drawn effects; parts marked `hit` are knocked back, also from Remix `can_be_hit`; since 2027-01-02 a thing that bounces off or falls flies under gravity and bounces on the bottom edge of the stage; it does not collide with the avatar's parts or other things) |
| Move/scale/shake one **part** from outside | ✔ (an effect can move, turn, scale, shake or fade one part, and plays from a reward or the local API) |
| Local API for Stream Deck / bots | ◐ (speaking, expression, toggles, effects; [guide](guide/control.md)) |
| MIDI / gamepad triggers | ◐ (gamepad buttons, sticks and d-pads, MIDI notes and knobs work the pult's tiles, read from Linux's own device files with no library; tried with made-up device files, not a real controller) |
| PSD import, auto-crop, file manager | ◐ (Krita, OpenRaster and PSD import; empty edges cut on the way in; avatars can be deleted with undo; no file manager for pictures) |
| Import Remix / Plus / RahiTuber | ✔ (states become expressions or toggles; sprite sheets play) |

## 3. Product shape (decisions this plan makes)

### 3.1 People, not Fluxer IDs

Today a person **is** a Fluxer ID (`123` or `123@host`). A standalone app needs people without
Fluxer. Introduce a **person**:

```text
Person { id: "me" | "p_<random>", name, avatar_set, speaking_sources: [...], aliases: [fluxer:123, fluxer:123@host, twitch:login, room:<peer key>] }
```

- `me` is the streamer, always exists, cannot be deleted.
- Fluxer IDs become **aliases**; existing `roster.json` entries migrate to persons with one
  `fluxer:` alias each. Redeem `Target::Person { fluxer_user_id }` gets a `person_id` form; old
  rules keep loading (serde alias).
- "From text" targeting matches names and every alias (Fluxer ID, Twitch login of a friend who
  streams, room nick).

### 3.2 Speaking sources (one hub, many inputs)

The hub already takes speaking from test buttons, Fluxer voice and `POST /api/speaking`. Make
the source explicit and add **level** (0–1) and optional **mouth shape**:

| Source | Gives | Where it runs |
|---|---|---|
| Local microphone (new) | level, phoneme, scream | server, Rust (`cpal` capture + FFT) |
| Fluxer voice (have) | speaking, level (`Participant.audioLevel` **[gk]**) | OBS page, livekit-client |
| Room peer (new, §3.4) | level, phoneme from the friend's own mic | friend's FluxTuber → host |
| Browser mic page (new) | level, phoneme computed in the friend's browser | friend opens a link, allows the mic |
| API / test buttons (have) | speaking | anything |
| Later, research: Mumble | speaking | server |

Only levels and shape codes travel, never audio. Phonemes exist only for sources that see the
audio (local mic, room peer, browser mic); Fluxer voice friends get loudness only, and the
overlay falls back to open/closed mouths for them.

### 3.3 Three model levels, one file format

The maintainer wants simple and detailed models side by side. Keep **one** `.fluxtuber` format with
optional blocks; the editor shows only what the chosen level needs.

| Level | Format pieces |
|---|---|
| Simple | `frames` (have) + `expressions` of frame sets + play modes |
| Medium | `rig` (have) + `expressions` + `toggles` + bounce/breath/squish + tint |
| Detailed | + phoneme and scream pictures, sprite sheets, physics, appendages, clip, blend, follow |

New optional manifest fields (alpha: format v1 may still gain optional fields, FORMAT.md):

- `expressions[]`: `{ id, name, overrides }` where `overrides` is per-part `visible` / `image`
  / transform deltas for rigs, or a full frame set for `frames` avatars. First entry is the
  default. Remix and RahiTuber states import into this.
- `toggles[]`: `{ id, name, parts[], mode: toggle | held | cycle, group }` (Remix assets and
  RahiTuber tag states on import). Independent of expressions.
- Part fields: `mouth` gains `a|e|s|p|w|scream` (old readers treat unknown as `any`, so this one
  needs a check: an old reader would draw every mouth at once; gate behind `format_version` 2 or
  a `requires` list, decided when it is built; screaming was built 2026-12-21 as a part field
  `scream` beside `mouth`, allowed in version 1 while FluxTuber is in alpha), `tint`, `blend`, `fade_ms`, `sheet {cols,
  rows, fps, loop, frozen_frame}`, `play: loop | sync | restart | once`, `bounce_ignore`,
  `breath {...}`, `physics {drag, spring, stretch, limit}`, `appendage {...}`, `clip_to`.
- `effects` gains `bounce.kind: start | loudness | rhythm | once`, `squish_on_blink`,
  `scream_threshold` (built 2026-12-21 as `bounce_on_talk.kind` and `scream {level, shake_px}`).
- **No hotkeys in the avatar file.** Keys, MIDI and redeems belong to the streamer's settings,
  so a friend's file stays portable and safe.

### 3.4 Shared PNGTubing without Fluxer: rooms

A **room** is a set of persons whose avatars and speaking states are shared live.

- One FluxTuber is the **room host** (any member's, or a VPS one in open/moderated mode).
  Others connect **out** to it over WebSocket with an **invite code** (random, revocable,
  printed as a link + QR in the studio).
- A member's own FluxTuber sends: its avatar file (once, by hash), speaking level/phoneme,
  expression/toggle changes, and redeem effects it wants others to show.
- Every member's overlay shows the whole room, so friends who stream all show each other.
- A friend without FluxTuber opens the host's **mic page** in a browser (phone works), picks an
  avatar from the host's library or uploads one, allows the mic. Needs the host reachable
  (same network, VPS, or a tunnel the maintainer already uses).
- Avatar records are signed by the member's key (Ed25519, ARCHITECTURE §10 "later") so a
  friend's update shows on every stream.
- Fluxer voice stays a first-class way into a room: the bot's speakers map to persons by
  `fluxer:` alias.

### 3.5 Viewers acting on the streamer **and** friends

Today: rule "reward → effect → target", target by Fluxer ID / typed text / everyone, drawn in
the streamer's own overlay. Extend in four directions:

1. **Actions, not only effects.** `Action` = `Effect(...)` (have) | `Expression { id, seconds }`
   | `Toggle { id, on | off | flip, seconds }` | `Throw { item, count }` | `PartMotion { part,
   shake | bounce | move | scale | spin, seconds }` | `Bounce`.
   Timed actions return to the previous expression/toggle when the time ends (RahiTuber's
   state timeout).
2. **Targets**: `person`, `from_text` (names + aliases), `everyone`, `speaking` and `random`
   (both done 2026-12-24: whoever speaks, and one person on stream at random), plus
   `random_in_room`, `me`.
3. **Triggers**: channel points (have), SyrnykCast (have), then Twitch follow / subscribe /
   cheer bits ≥ N / raid (EventSub, same socket, scopes listed per trigger), then chat commands
   (`!hat`, scope `user:read:chat`, done 2026-12-26). Per-viewer limits (done: a rule's cooldown for each viewer).
4. **Across streams, with consent.** On the streamer's own overlay a redeem may touch any
   friend's avatar (it is their stream; first brief: redeems are set by the streamer). To also
   show it **on the friend's stream**, the action is forwarded to the room and the friend's
   FluxTuber plays it only if the friend switched on "show effects from friends' viewers" (off
   by default, per friend, with a pace limit). Expressions/toggles of a friend's avatar can be
   changed by another stream's viewers only if the friend marks them `viewer_ok` in their own
   settings.

### 3.6 Rendering: keep one renderer

The overlay (DOM + CSS transforms, `assets/overlay.js`, 293 lines) stays the only on-stream
renderer: it is light (0.13 % idle) and OBS has it. Two needs push beyond DOM:

- **Appendages and meshes** need triangle strips: add a WebGL2 canvas path for avatars that use
  them, DOM for the rest (measure both).
- **The native editor preview** in the studio must show the same pose. Recommendation: move the
  pose maths (transforms, wobble, bounce, breath, physics, appendage chain) into a small Rust
  crate `fluxtuber-rig` with no I/O, build it native for the studio and as WebAssembly for the
  overlay, and keep the JS drawing code. One maths, two drawers, a property test that both agree.
  Trade-off: a wasm32 target in `check.sh` and the PKGBUILD; worth it before physics lands,
  because physics written twice drifts. The stage that needs it decides (latest: Stage F).

### 3.7 Inputs on Linux (X11 and Wayland, including Smithay-based compositors)

- **Hotkeys**: global keys under Wayland go through the xdg-desktop-portal **GlobalShortcuts**
  interface **[gk]**; compositors that lack the portal (several Smithay-based ones) need a
  fallback. Fallbacks: studio buttons, local API (Stream Deck / Touch Portal /
  OpenDeck), MIDI (ALSA sequencer), gamepad (evdev, user in `input` group; opt-in, explained).
- **Mouse follow** on Wayland has no global pointer position for normal clients **[gk]**: offer
  gamepad/MIDI/keyboard follow first, mouse only on X11 or via the compositor.
- **Microphone**: `cpal` over ALSA; PipeWire users need `pipewire-alsa` (Arch `extra` **[gk]**;
  **not verified against Artix repos**: the sandbox cannot reach them, check on a real Artix system).

## 4. Stages

Each stage ends in something the maintainer can try. Sizes: S is small, M medium, L large. Every stage: requirements rows, RESEARCH facts, Ukrainian + English texts, guide
update, `check.sh`, window check, docs/STATUS.md. New dependencies only after a licence and
supply-chain check
and the maintainer's go-ahead (no dependency changes without asking).

This plan starts **after** the editors item (redeem and avatar editors into the
studio); Stage A can run in parallel because it touches the server and a new studio page only.

### Stage A — Solo streaming without Fluxer (M)

Goal: a streamer with no Fluxer gets a talking avatar in OBS in a few clicks.

- `Person` model with `me` and aliases; roster migration with a test on an old `roster.json`.
- Local microphone in the server: device list, level meter, threshold, close delay, noise gate,
  push-to-talk key (studio button first, global key when Stage B lands), mute after N s.
  First step done without a new dependency (2026-12-21): the `/mic` page listens in the
  browser (measured on the audio thread by an AudioWorklet; keeps working in a background tab, checked by `tools/browser/mic_background_check.js` in a Chromium with a window) with device, level, threshold
  and close delay, and sends talk and loudness over the `/api/mic` WebSocket, which makes the
  person quiet when it closes, and a mute button (key M) that shows the person as muted; `tools/browser/mic_check.js` checks it with Chromium's fake
  microphone, including a closed and a crashed tab.
- Hub carries level; overlay bounce-by-loudness uses it. Done 2026-12-21: hub event `level` in
  50 steps; `bounce_on_talk.kind` `start | rhythm | loudness` (FORMAT.md), RahiTuber bounce types
  1–3 import to them, the arrange editor picks the kind; `tools/browser/bounce_check.js`.
- Studio first run asks: «Сам», «З друзями у Fluxer», «З друзями без Fluxer (кімната)»; each
  answer opens its checklist. Done 2026-12-22 for the first two: the start page asks how you
  stream and shows its own steps; the solo list ticks the microphone page while the server
  counts it open (`mic_pages` in `/api/state`). The room answer came 2026-12-25: microphone page, public door, sign-in with Fluxer and an invite, each ticked from `/api/state`. «Вручну» panel shows device, sample rate, levels. The microphone page shows the device, the
  sample rate, the channels and whether the browser cleans up noise (2026-12-25).
- Checks: fake audio device in tests (feed samples into the analyser, not cpal); CPU and RSS
  while talking (target: under 1 % of one core, under 15 MB server).
  Measured 2026-12-29 with a release build and an ALSA device fed at 48 kHz in real time
  through a pipe, talking half the time: 0.4 % of one core while listening, against 0.0 %
  idle. Memory missed the target: the whole server holds 20 MB at rest and 23 MB while
  listening, so the microphone adds about 3 MB.
- New deps (ask): `cpal`; FFT can wait for Stage D. Done 2026-12-25 with `cpal` 0.18.2 (ALSA):
  `src/local_mic.rs` listens on its own thread, counts as a microphone page (hotkeys,
  push-to-talk, "own microphone wins"), settings in `local-mic.json`, the studio's «Мікрофон»
  page; the container image is built without it. Done since: vowels (2026-12-26), and the threshold set from
  3 seconds of quiet, «Виміряти тишу» (2026-12-29). Not yet: mute after N s, and CPU and
  memory on a real microphone.

### Stage B — Expressions, toggles and triggers (M)

- Format: `expressions`, `toggles` (§3.3); FORMAT.md, Python encoder, fixtures together.
- Overlay: switch expression with optional cross-fade; toggles with toggle / held / cycle.
- Triggers: studio buttons, local API, global keys via portal (where the compositor has it; else MIDI or
  API), schedule ("every 30 ± 10 s"), "only while talking / silent". Schedule done
  2026-12-25: rule trigger `timer` (`every_seconds` 10 to 86400, `spread_seconds`), through the
  same dispatcher; "only while talking" is the `speaking` target, "only while silent" the `quiet` one.
- **Local API**: `POST /api/people/{id}/expression`, `/toggle`; a ready URL per
  expression for Stream Deck; a small WebSocket command set: `expression`, `toggle`, `list`, `shake/bounce/move` (part actions land in Stage D).
- Redeem actions `Expression` / `Toggle` with seconds (§3.5 step 1).
- Importers: Remix states → expressions, Remix assets → toggles; RahiTuber states → expressions
  /toggles (tags too). Fixtures from `tools/import/make_import_fixtures.py`.

### Stage C — Animation for simple and medium models (M)

- Picture play modes (loop / sync with mouth / restart on show / once and hold), sprite sheets
  with frozen frame, pixel-art rendering switch. Restart on show done 2026-12-25 as sheet
  `restart`; sync with the mouth is a sheet on a mouth part with `restart`. Pixel art done 2026-12-22: `effects.pixel_art`
  (overlay, «Розставити частини» with its preview, the web editor; `tools/browser/pixel_check.js`).
- Bounce kinds (start, loudness, rhythm, once, on expression change; all done: "once" is
  `start`, RahiTuber's `bounceType` 3 imports as it, and the jump on a mood change is
  `effects.bounce_on_mood` since 2026-12-22), idle breathing, constant
  spin, squish on blink, darken/brighten (have), tint, rainbow, fade in/out, blend modes
  (CSS `mix-blend-mode`), scream picture + vibrate (from mic level). Done 2026-12-21: scream
  (`effects.scream`, frames `scream`, part `scream`; both studio editors, the web editor and
  the overlay; `tools/browser/bounce_check.js`). RahiTuber `ScreamSprite` imports as a scream part (2026-12-22); its scream threshold is not read, the usual level is used.
- Memory: load only the active expression's pictures when the avatar is large;
  warn at > 2048 px parts (Remix atlas advice), offer auto-crop of transparent edges. Auto-crop
  done 2026-12-22: uploads and imports trim rig pictures (`fluxtuber-import` `trim_rig`, pivots
  move with the cut; mirrored and swapped parts are left), checked on screen by
  `tools/browser/trim_check.js`. Pictures are served with `no-cache` and an ETag, so a
  replaced avatar file shows at once. The arrange editor warns about pictures over 2048 px on a side (2026-12-22).
- Checks: overlay CPU per feature in headless Chromium (like the 2026-12-17 measurements). Done
  2026-12-25: `tools/browser/overlay_cost.js`, numbers in docs/STATUS.md; a bending part now
  draws at about 30 frames a second, which halved its cost.

### Stage D — Viewers on everyone's avatar (M)

- Part actions (shake / bounce / move / scale / spin a named part, with reset) from redeems and
  the API. A `motion` effect can name one part (2026-12-22, `tools/browser/part_motion_check.js`),
  so any reward or API call that plays an effect can move just a hat or an ear.
- **Throwables**: thrown pictures with gravity and spread that hit the avatar (Remix idea);
  parts marked "can be hit" react (impulse into the Stage F physics later, a simple recoil now: done 2026-12-25 as part `hit`).
  Streamer uploads item pictures; built-in tomato/bonk stay.
- Targets `speaking` and `random` (done 2026-12-24), `random_in_room`, `me`; Twitch follow / sub / cheer / raid triggers
  (done 2026-12-24: rule `trigger`, gifts too, "at least" with the biggest fitting rule winning);
  per-viewer limits (a pause for one viewer per rule, done 2026-12-22); "stop all" covers new
  actions.
- Phonemes A/E/S/P/W from the local mic: own band analysis written from the idea (not RahiTuber's
  code), with a calibration screen («скажи "а"») instead of hidden tolerances. New dep (ask):
  `realfft` or `rustfft`. Done 2026-12-24 for vowels without a new dependency: the browser
  microphone page finds F1 and F2 by linear prediction on the audio thread
  (`assets/vowel-ear.js`), with a calibration per vowel; parts take `vowel` (FORMAT.md);
  `tools/overlay/vowel_ear_check.js`, `tools/browser/vowel_check.js` and
  `tools/browser/vowel_mic_check.js` (a made-up voice as Chromium's fake microphone).

### Stage E — Rooms: shared PNGTubing without Fluxer (L)

> Replaced (2026-12-18) by stages E1–E5 of `docs/instance-voice/DESIGN.md` §11. Kept here
> for context.

- Room host, invite codes (revocable, expiring), member list in the studio, QR.
- Member link: avatar by hash, speaking level/phoneme, expression/toggle changes, forwarded
  actions with consent (§3.5 step 4). Rate limits and size limits on every message; files go
  through the `fluxtuber-format` hostile-input reader.
- Browser **mic page** for friends without FluxTuber (phone width checked).
- Overlay layout options still missing (docs/STATUS.md): only people in voice/room, alignment, names,
  cross-fade, `except=me`.
- Signed avatar records (Ed25519) so a friend's update reaches every stream.
- Security review before the maintainer exposes a
  host to the internet; open/moderated modes reuse this.

### Stage F — Detailed rigs: physics and appendages (L)

- `fluxtuber-rig` crate (§3.6) if not done earlier; property tests native vs wasm.
- Motion parent with drag, spring, distance limit, stretch (linear / keep volume); "ignore
  bounce" (done 2026-12-22 as part `ignore_bounce`, also read from PNGTuber Plus); physics from parent motion; hit reactions for throwables.
- Appendages (chain of segments, stiffness, damping, gravity, curvature, auto wag, anchor),
  drawn on a WebGL2 canvas; Remix `WiggleApp` import stops being a warning. Done 2026-12-25
  without WebGL: part `bend` draws the picture as triangle strips on a 2D canvas
  (`assets/bend.js`, `tools/overlay/bend_check.js`, `tools/browser/bend_check.js`); no anchor
  to a second part yet. Remix appendages come in as parts that bend (2026-12-27, from the tail
  of the Pickle demo models: the line starts at the sprite, along the picture's width).
- Clip to parent / clip masks; follow gamepad / MIDI / keyboard (mouse on X11 only, §3.7). Done: clip masks; a look follows a gamepad's left stick (X11 and Wayland) or W A S D and the arrows (X11), 2026-12-28; MIDI and the gamepad work the pult's tiles.

### Stage G — Full editor in the studio (L)

Split into stages A1 to A5 and moved earlier in [editor/ASSEMBLY-EDITOR.md](editor/ASSEMBLY-EDITOR.md)
(2026-12-19: assembling and rigging drawn parts, as polished as the ArtCraft apps; no painting).


- Native editor for all three levels: layer tree with drag, pivot handle, z order, role
  checkboxes, expressions and toggles panels, physics panel under «Додатково», live preview
  with a «говорю / мовчу / кричу / кліп» simulator and the mic.
- PSD import (layers → parts, names → roles), auto-crop, file manager reusing pictures.
- Templates per level («просто 2 картинки», «шари з ротом і очима», «з хвостом»), «Вставити
  приклад», guides for each level with canvas presets (have) and the AI description (have).

### Stage H — Optional extras (pick by demand)

- Native avatar window (transparent, for people without OBS browser source or for a virtual
  camera through OBS) drawing with the same rig crate.
- Face tracking, both ways the maintainer asked for (2026-12-26): a camera the streamer already
  set up in OBS, and the program's own recognition of eyes and other movements. First idea:
  OpenSeeFace over UDP (BSD-2 **[gk]**), eye gaze and blink. Done 2026-12-26 (`src/face.rs`,
  `assets/face.js`, the studio's «Камера» page, [guide](guide/face.md)): FluxTuber reads
  OpenSeeFace's packets on 127.0.0.1 (layout read from its sender and reader, no code taken),
  and one person's avatar blinks, opens its mouth if chosen, leans and tilts, counted from
  «Сиджу прямо». OpenSeeFace reads any camera, OBS's virtual camera included, so a camera set
  up in OBS works. Tried with packets made by a script, not with OpenSeeFace and a camera.
  Done 2026-12-27: recognition inside FluxTuber itself (crate `fluxtuber-face`: OpenSeeFace's
  face, landmark and gaze models run with tract, a V4L2 camera read by the server with
  linuxvideo, models downloaded with one press), and parts with a `look` that follow the eyes.
  Checked on real photos, not yet with a real camera. Done 2026-12-28: the eyes' look with
  OpenSeeFace beside FluxTuber too, from the pupils it sends with the landmarks.
- Normal-map light (done 2026-12-31, part `normal_map` and `effects.light`), colour-blind
  helper (done 2026-12-31: the placing page shows the avatar without red, green or blue cones
  or without colour, Brettel 1997 as computed by libDaltonLens), trained phoneme profiles.
- Other voice sources for rooms: Mumble (research first). No Discord integration at all
  (maintainer, 2026-12-26).

### Stage I — A version for Windows (L, planned 2026-12-30)

For streamers who use PNGTuber Plus on Windows today and want to move: their `.save` files
already open in FluxTuber ([bringing an avatar over](guide/bring-avatar.md)), so the work is
the program itself. What stands in the way, read from the code on 2026-12-30:

- **Builds for Windows (2027-01-01, run in Wine 2027-01-02):** the server and the window build and link for
  `x86_64-pc-windows-gnu` with MinGW, with the local microphone (`cpal`'s WASAPI backend) and
  the face models; `scripts/check.sh` runs clippy for Windows whenever that target and MinGW are
  installed, so it keeps building. On 2027-01-02 both ran in Wine 9.0 (STATUS.md, Windows);
  a real Windows is still to try. What changed for it: the data folder is
  `%LOCALAPPDATA%\FluxTuber` and the window's settings `%APPDATA%\FluxTuber\studio.json`
  (both readable only by the user and the system, so the secrets in them need no Unix file
  modes); the window starts `fluxtuber.exe` from beside itself in a process group of its own
  and with no console window; gamepads, MIDI controllers and the camera are left out on
  Windows (nothing is found), each waiting for its Windows way below.
- **Linux-only now, each needs a Windows way:**
  - Key combinations while another window is in front: an X11 key grab (`global_keys.rs`) and
    the Wayland portal (`portal_keys.rs`). Windows: `RegisterHotKey`, done 2027-01-02 through
    the `global-hotkey` crate (Apache-2.0 OR MIT, Windows builds only), which also reports the
    key coming up for «Тримати, щоб говорити» (`win_keys.rs`). The combinations are registered
    on the window's own thread, whose event loop delivers them, and let go when the window stops
    listening. Its tests ran in Wine; in the window a combination reached its tile there, but
    Wine passes registered combinations only while one of its own windows is in front, so the
    "another window in front" part waits for a real Windows.
  - Gamepad and MIDI: read from Linux's device files (`controllers.rs`). Windows: XInput or
    Windows.Gaming.Input for gamepads, the Windows MIDI API.
  - Parts that follow the mouse and W A S D: read from X11 (`face/pointer.rs`, `face/keys.rs`).
    Windows: `GetCursorPos` and `GetAsyncKeyState`.
  - The camera for FluxTuber's own face tracking: V4L2 through `linuxvideo` (`face/camera.rs`).
    Windows: Media Foundation. OpenSeeFace over UDP needs no change.
  - Starting with the desktop: XDG autostart (`autostart.rs`). Windows: a shortcut in the
    Startup folder or the `Run` registry key. Until then the setting is hidden on Windows
    (2027-01-01), where a file in an XDG folder would be written and never read.
  - File choosers: zenity or kdialog (`picker.rs`). Windows: the system's own dialog, done
    2027-01-01 through `powershell.exe -EncodedCommand` with Windows Forms, the title and names
    passed in environment variables; built and its pieces tested on Linux, not run on Windows.
  - Opening a web address: `xdg-open` (`app/open.rs`). Windows: the shell's URL handler
    (`rundll32 url.dll,FileProtocolHandler`), done 2027-01-01 without `cmd.exe`, so an `&` in
    an address stays part of it; not run on Windows. The export folder falls back to
    `%USERPROFILE%\Downloads` there.
  - File names: an avatar called `Con` or `NUL` got an id Windows can not use as a file name.
    Since 2027-01-01 such ids and suggested file names get `-avatar` after them on every system
    (`fluxtuber-format`'s `names.rs`), so a data folder moves between systems whole.
- **Packaging:** no installer yet. `scripts/package-windows.sh` (2027-01-01) builds the zip
  from Linux: both programs (release, stripped), a short README in English and Ukrainian and
  the licences, and it stops when the programs would need a library that is not part of
  Windows. Nothing from it is published. Next: an MSI or an installer built in CI, signed if
  that becomes possible. Both programs carry FluxTuber's icon for Explorer since 2027-01-01, made from the desktop icon when the zip is built (seen in the files' resources, not on Windows). Containers, the PKGBUILD and the
  dinit/OpenRC/systemd services stay Linux-only.
- **Checks:** `scripts/check.sh` is a shell script; a Windows CI job runs `cargo test` and the
  browser checks. Nothing here has been built or run on Windows yet.

Each item gets a small step of its own: first the server and the window start, with keys only
while the window is in front; then hotkeys; then gamepad, MIDI and camera.

## 5. Requirement rows to add (for `docs/REQUIREMENTS.md`)

Request: FluxTuber should be a PNGTuber program
for both shared and solo PNGTubing, supporting simpler and more detailed models, a separate program beyond
the Fluxer use case, where viewers can affect both the streamer's and their friends' avatars.

| # | Requirement |
|---|---|
| R34 | FluxTuber works as a standalone PNGTuber program: solo (own microphone) and shared, with Fluxer as one of several voice sources. |
| R35 | The features in §2, staged (this plan §4). |
| R36 | Simple, medium and detailed avatar models in one file format and one editor. |
| R37 | Viewers can affect the streamer's avatar and friends' avatars (expressions, toggles, throws, part motion, effects); effects on a friend's own stream need the friend's consent. |

## 6. Open questions for the maintainer (one at a time, when the stage needs it)

1. Answered 2026-12-26: key combinations the user sets in the program, plus clickable tiles in
   the program for the same actions; the commands for compositors and Stream Decks stay.
   Done 2026-12-26: the studio's «Пульт» page (tiles, combinations kept by key place in
   `studio.json`). On X11 the combinations with Ctrl, Alt, Super or their own keys (F1 to F24,
   number pad) also work while another window is in front, through a key grab with `x11rb`
   (=0.13.2, the version the window toolkit already uses). Wayland: the compositor's own
   hotkeys with the commands, and since 2026-12-27 the GlobalShortcuts portal where the desktop
   has one, after the streamer ticks it (zbus =5.19.0); tried against a pretend portal on a
   private session bus, not yet with KDE, GNOME or Hyprland (§3.7).
2. Stage E: will rooms usually run on someone's home PC (same network or tunnel) or on a VPS?
3. Answered 2026-12-26: no Discord support.

Other answers of 2026-12-26: built-in effect sounds under a free licence; the streamer chooses
who may take off an "until I take it off" costume (a reward, a chat command, a donation, or only
the streamer); a missed throw flies past rather than hitting a neighbour, and whether it may miss
at all is a setting; relays for the room-by-key connection (E3b) are on by default, and the
switch says that a relay sees IP addresses but not what is sent; release 0.0.1 waits for the
maintainer's own check on their PC.

## 7. Not checked

- Nothing here was built or run; claims about the imported file formats come from their source at
  the commits cloned on 2026-12-18; **[gk]** items are general knowledge.
- Artix package names (`pipewire-alsa`, build deps of `cpal`) not checked against Artix repos.
- Whether LiveKit's `audioLevel` arrives for remote participants often enough for
  bounce-by-loudness: check in the first real Fluxer run.
