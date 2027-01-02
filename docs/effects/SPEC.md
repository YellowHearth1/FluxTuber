# FluxTuber effect constructor: format, behaviour and editor

_Draft 1, 2026-12-18. Slice 1 is implemented; see §12 for the order of the rest._

## Коротко українською

Ефект перестає бути шматком коду. Він стає файлом-рецептом, який можна зібрати у вікні
налаштувань, поділитися ним з другом і змінити будь-коли. Рецепт складається з шарів:

- **кидок**: картинка (свій GIF, APNG чи WebP) летить з випадкового краю екрана у випадкову
  точку аватара; шанс влучити задається повзунком; на влучання і на промах свої наслідки;
- **перевдягання**: аватар на заданий час отримує інший одяг: свій костюм з файла аватара,
  спільні картинки для всіх, або просто інший колір;
- **картинка**: щось з'являється над аватаром, на ньому чи по всьому екрану;
- **рух аватара**: трусити, крутити, підстрибнути, відлетіти від удару;
- **звук** і **напис** («{глядач} кидає помідор!»).

Новачок збирає ефект майстром за 4–5 кроків, досвідчений відкриває вкладку «Вручну» з
усіма шарами на часовій шкалі. Усі 8 нинішніх ефектів переписані в цей формат (тека
`builtin/`), тож на стрімі вони виглядатимуть так само.

---

## 1. Goals and non-goals

Goals:

1. An effect is **data**, not code: a file the streamer builds, edits, exports and imports.
2. Building blocks: outfit swap (full costume for every state), user pictures (GIF, APNG, WebP,
   PNG), motion paths (from a random edge to a random point), hit probability with separate hit
   and miss outcomes and a hit reaction on the avatar, timing, sound, stacking and limits,
   target (the streamer or a friend's avatar).
3. "Flexible and of high quality": random but reproducible, direction-aware reactions, hit
   boxes on drawn pixels rather than the empty canvas, smooth transitions.
4. Light on CPU and RAM during a stream (R31): no per-frame JavaScript, compositor-only
   properties, hard limits.
5. Simple for everyone: a wizard and a manual mode side by side,
   examples one press away, plain-word guards.
6. The 8 existing effects keep their look and keep working in existing `redeems.json` files.

Non-goals for this spec: viewer scoreboards, effects triggered by chat words or hotkeys (the
format allows them later; only the trigger changes), physics between projectiles, 3D, video
files (MP4/WebM: heavy to decode, ask the maintainer before adding).

## 2. Where it fits

```text
Twitch / SyrnykCast redemption
   → fluxtuber-redeems::Dispatcher (rule: reward → effect id + params + target + cooldown)
   → server rolls hits, picks a seed, records long-lived costumes
   → hub event {t:"effect", effect, rev, seed, hits, params, ...}  (one per target avatar)
   → overlay: effects interpreter (assets/effects-core.js pure + assets/effects.js DOM)
studio "Нагороди → Ефекти": library, wizard, manual editor  ⇄  /api/effects
```

What changes in existing code:

| Place | Now | After |
|---|---|---|
| `fluxtuber-redeems/src/effect.rs` | `enum Effect` with 8 names | `EffectId(String)`; built-in ids are the old names |
| `Rule.effect` | enum | `EffectId` + optional `params` overrides (same JSON for old files) |
| `Fired` | `effect: Effect` | `effect`, `rev`, `seed`, `hits`, `params` |
| `hub.play_effect` | `(id, Effect, viewer)` | `(id, &FiredEffect)` |
| `assets/effects.js` | 8 hard-coded builders | interpreter of the effect format; hard-coded builders deleted once the built-ins match |
| new | | `fluxtuber-format::effect` (types, reader, validator), `src/effects.rs` + `src/effects_http.rs` in the server, studio pages `effects*.rs` |

Old `redeems.json` keeps loading: `"effect": "tomato"` deserialises into `EffectId("tomato")`,
and `tomato` is a built-in id. A newer file with a user effect id read by an older FluxTuber
fails to parse; downgrading is not supported (say so in docs/STATUS.md).

## 3. The effect file

### 3.1 Container: `.fluxtuber-effect`

Same zip rules and reader hardening as `.fluxtuber` (FORMAT.md "Container"), different names
and smaller limits:

| Entry | Content |
|---|---|
| `effect.json` | Manifest, UTF-8 JSON, written first. Hidden entries (a name part starting with `.`) are refused. |
| `images/<name>` | PNG/APNG, GIF, WebP, sniffed by first bytes (reuse `archive::PictureKind`). No SVG: scripts. |
| `sounds/<name>` | Ogg (Vorbis or Opus, `OggS`), MP3 (`ID3` or frame sync `FF Ex/Fx`), WAV (`RIFF....WAVE`). |

Limits: file ≤ 32 MiB; manifest ≤ 256 KiB; each picture ≤ 8 MiB; each sound ≤ 2 MiB;
≤ 128 entries; picture ≤ 2048 px per side; decoded size of an animated picture
(frames × width × height) ≤ 64 megapixels; sound ≤ 15 s. Readers enforce sizes on the real
decompressed bytes; pixel and frame counts are checked by the server when a file is saved
(header parsing only, no full decode: GIF logical screen + frame count, PNG IHDR + `acTL`,
WebP `VP8X`/`ANIM` chunks; Ogg/MP3/WAV duration from headers, unknown duration = refuse).

Built-in effects are plain `effect.json` files compiled into the server (`include_str!`); their
pictures are vector shapes drawn by the overlay and named `builtin:<shape>`.

Nothing in an effect may point outside the file: no URLs, no absolute paths. A shared effect
can not track whoever plays it.

### 3.2 Manifest

```json
{
  "format": "fluxtuber-effect",
  "format_version": 1,
  "id": "tomato",
  "name": { "uk": "Помідор", "en": "Tomato" },
  "author": "",
  "icon": "builtin:tomato",
  "caption": true,
  "stacking": { "mode": "queue", "max_waiting": 5 },
  "params": [],
  "layers": [ ]
}
```

| Field | Default | Meaning |
|---|---|---|
| `format`, `format_version` | required | `fluxtuber-effect`, 1. Bigger version → "made by a newer FluxTuber". |
| `id` | required | 1–64 chars `a-z 0-9 - _`. Unique in the library; import renames on clash (`tomato-2`). |
| `name` | required | String, or `{ "uk": …, "en": … }`; 1–60 chars each. |
| `author` | `""` | ≤ 100 chars. |
| `icon` | first picture used | Picture shown in lists. |
| `caption` | `true` | Viewer's name above the avatar while the effect plays (today's behaviour; `?names=0` still hides it). |
| `stacking` | `{"mode":"queue","max_waiting":5}` | §5. |
| `params` | `[]` | Knobs a rule may override, §3.6. |
| `layers` | required, 1–32 | §3.3. |

Unknown fields are ignored inside version 1, as in FORMAT.md.

### 3.3 Layers

Every layer has:

| Field | Default | Meaning |
|---|---|---|
| `kind` | required | `motion`, `costume`, `sprite`, `throw`, `sound`, `text`. |
| `at_ms` | 0 | Start, from the start of the effect (or from the impact inside `on_hit`/`on_miss`). 0–30 000. |
| `label` | `""` | Name in the editor only, ≤ 60 chars. |
| `enabled` | `true` | Switched-off layers are kept but not played. |

The effect ends when every one-shot layer has ended. One-shot part of an effect: ≤ 30 s.

#### `motion`: the avatar itself moves

```json
{ "kind": "motion", "duration_ms": 700, "easing": "ease-in-out", "origin": "bottom",
  "repeat": 1, "mirror": "none",
  "keyframes": [ { "x": 0 }, { "x": -0.06 }, { "x": 0.06 }, { "x": 0 } ] }
```

- Keyframe fields, all optional: `offset` (0–1; missing = spread evenly, as in the Web
  Animations API), `x`, `y` (fractions of the avatar's own width and height, so `0.06` =
  `translateX(6%)` today), `rotate` (degrees, clockwise), `scale`, `sx`, `sy`, `opacity` (0–1).
  2–32 keyframes.
- `easing`: `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, or
  `cubic-bezier(a,b,c,d)` with checked numbers. `steps()` is not allowed (looks broken in OBS).
- `origin`: `bottom` (today's `50% 100%`), `center`, `top`.
- `repeat`: 1–20.
- `mirror`: `none` or `flight`. With `flight` (only inside `on_hit`/`on_miss`), `x` and `rotate`
  change sign when the projectile came from the right, so a hit always pushes the avatar away
  from the thrower.
- Several motions on one avatar at once **add up** (`composite: "add"`), so a hit reaction
  during a shake still looks right.
- `part` (optional): the id, or else the name, of one rig part (1–100 characters). Then only
  that part's picture moves, about its own pivot, and `x`/`y` are fractions of that picture;
  `origin` is not used. A frames avatar, or an avatar with no such part, does not move at all.
  Example: [`hat-wiggle.json`](examples/hat-wiggle.json).

#### `costume`: the avatar changes clothes

```json
{ "kind": "costume", "duration_ms": 60000,
  "source": { "from": "effect" },
  "frames": { "idle": "images/frog.png", "talk": "images/frog-talk.png" },
  "fallback": "skip",
  "transition": { "kind": "puff", "ms": 350 } }
```

- `duration_ms`: 500 ms – 30 min, or `"until_stopped"` (removed by "Stop all effects", by
  another costume, or after 4 hours as a safety net).
- `source.from`:
  - `avatar`: `{ "from": "avatar", "costume": "frog" }`: the target avatar's own costume with
    this name (needs avatar costumes, §8). Lets every friend wear their own drawn version.
  - `effect`: the layer's own `frames` for every state: `idle` required; `talk`, `blink`,
    `talk_blink` optional (missing ones fall back to `idle`/`talk`, as FORMAT.md frames do).
    Talking and blinking keep working because the overlay swaps the frame set, not one picture.
    `fit`: `avatar_box` (default; scale to the avatar's drawn box, bottom-centred) or
    `canvas` (same canvas as the avatar; for costumes drawn on a friend's template).
  - `parts` (rigs only, "Додатково"): `{ "from": "parts", "parts": { "hat": "images/crown.png" } }`
    replaces pictures of rig parts by part id or part name; parts that do not exist are ignored.
  - `filter`: `{ "from": "filter", "hue_deg": 120, "saturate": 1.5, "brightness": 1, "grayscale": 0, "invert": 0 }`
    recolours the avatar (one CSS `filter` on the avatar element; ranges: hue −180…180,
    saturate 0–4, brightness 0–4, grayscale 0–1, invert 0–1).
- `fallback` when the avatar has no such costume or is not a rig: `skip` or `effect_frames`
  (then the layer's `frames` must be given).
- `transition.kind`: `cut`, `fade` (cross-fade), `puff` (built-in smoke cloud sprite hides the
  swap); `ms` 0–2000. The same transition plays when the costume ends.
- One costume per avatar: a new costume replaces the current one (§5).
- Costumes that last longer than the one-shot part are **remembered by the server**, so a
  reloaded OBS scene shows them again with the remaining time (§6.3).
- Per-person overrides (the streamer picks a different costume for one friend) live in the
  server's settings, not in the shareable file (§6.4).

#### `sprite`: a picture appears

```json
{ "kind": "sprite", "image": "builtin:heart", "count": 7, "every_ms": 120,
  "size": { "of": "height", "value": 0.16, "min_px": 16 },
  "at": { "anchor": "center", "x": { "rand": [0.15, 0.85] }, "y": 0.68 },
  "attach": "avatar", "z": "front", "duration_ms": 1800, "easing": "ease-out",
  "keyframes": [ … ] }
```

- `image`: `builtin:<shape>` or `images/<name>`.
- `count` 1–50, `every_ms` 0–5000 between spawns.
- `size`: `of` = `height` or `width` of the avatar (or of the stage when `attach` is `stage`),
  `value` 0.01–4, optional `min_px`, `max_px`. Aspect ratio comes from the picture.
- `at`: where the sprite's **pivot** sits:
  - `anchor`: `center`, `head`, `face`, `body`, `feet`, `hit_box` (a random point inside the
    drawn area), `impact` (only inside `on_hit`/`on_miss`: where the projectile struck),
    `stage` (`x`, `y` are fractions of the overlay); with `x`, `y` given the anchor is ignored
    and they are fractions of the avatar box;
  - `dx`, `dy`: extra shift in fractions of the avatar box; `dx_self`, `dy_self`: extra shift in
    the sprite's own width and height (used by the built-in hearts, hammer and hand);
  - `pivot`: `[0.5, 0.5]` default, point inside the sprite that is placed and rotated around.
- `attach`: `avatar` (moves with bounce and motions, today's behaviour) or `stage` (stays where
  it is when the avatar moves).
- `z`: `front` or `behind` the avatar.
- `play` for animated pictures: `loop` (default) or `restart` (starts from the first frame when
  it appears). **Not checked yet:** whether Chromium/CEF restarts a GIF shared by several
  `<img>` elements; verify in headless Chromium before promising `restart`, otherwise build it
  with `ImageDecoder` (WebCodecs) only for pictures marked `restart`.
- `flip`: `none`, `random`, `flight` (faces the way the projectile flew).
- `units`: `avatar` (default: keyframe `x`, `y` are fractions of the avatar box) or `self`
  (fractions of the sprite's own size, like CSS `translateY(-40%)` on the hand today).
- Keyframes as in `motion`. Without keyframes the sprite appears, stays `duration_ms` and
  disappears; `fade_in_ms`, `fade_out_ms` (0–5000) add fades.

#### `throw`: something flies at the avatar

```json
{ "kind": "throw", "image": "images/tomato.gif",
  "size": { "of": "height", "value": 0.22, "min_px": 20 },
  "count": 1, "every_ms": 300,
  "from": { "kind": "screen_edge", "edges": ["left", "right", "top"] },
  "aim": { "anchor": "face", "spread": 0.15 },
  "flight_ms": 480, "arc": 0.3, "spin_deg": 360, "easing": "linear",
  "hit_chance": "$hit_chance",
  "projectile_on_hit": { "kind": "squash", "ms": 80 },
  "projectile_on_miss": { "kind": "fly_past" },
  "on_hit": [ … layers, times from the impact … ],
  "on_miss": [ … ] }
```

- `from`:
  - `screen_edge`: a random point on one of `edges` (`left`, `right`, `top`, `bottom`), just
    outside the overlay. The projectile lives in a stage-wide layer, so it really crosses the
    screen.
  - `beside`: `{ "side": "random"|"left"|"right", "distance": 0.8, "height": -0.4 }`: start
    `distance` avatar widths (plus one projectile size) to the side and `height` avatar heights
    above the aim point. This is today's tomato.
  - `point`: fixed `x`, `y` fractions of the overlay (a cannon in a corner).
- `aim`: `anchor` as in `sprite.at` (`face` by default) or fixed `x`, `y` fractions of the
  avatar box (the built-in tomato), `spread` 0–0.5: random offset in fractions of the drawn box,
  so throws do not all land on one pixel.
- `flight_ms` 100–5000; `arc` 0–2 (extra height of the path's middle above the straight line,
  in avatar heights; 0 = straight); `spin_deg` −1440…1440 over the flight, sign follows the
  direction; `easing` of the flight.
- `count` 1–20 projectiles, `every_ms` 0–5000 apart; each one rolls its own hit.
- `hit_chance` 0–100 (percent) or `"$param"`. The **server** rolls it (§6.1).
- Hit test: the aim point always lies inside the avatar's drawn box, so a hit lands on the
  character, not on transparent canvas. A miss aims at a point just outside the drawn box
  (between 0.1 and 0.35 box widths beyond its edge, on the far side from the start, chosen with
  the seed), so the miss is visible as a near miss.
- `projectile_on_hit.kind`: `squash` (flattens and fades, today's tomato), `vanish`, `stick`
  (stays on the avatar `ms`, attached, then fades), `bounce_off` (springs up and back towards the thrower, falls with gravity, bounces on the
  bottom edge of the stage and fades).
- `projectile_on_miss.kind`: `fly_past` (keeps flying off the screen), `fall` (drops with
  gravity to the bottom edge, bounces on it and fades), `land_beside` (stops next to the avatar, fades after `ms`).
- `on_hit` / `on_miss`: 0–16 nested layers of any kind except `throw`; their `at_ms` counts
  from the impact; `impact` anchor and `mirror: "flight"` work only here. Typical `on_hit`:
  splat sprite stuck at the impact, a direction-aware knockback motion, a sound, a short
  "dirty face" costume. Typical `on_miss`: a "dodge" motion and a "Промах!" text.

#### `sound`

```json
{ "kind": "sound", "file": "sounds/splat.ogg", "volume": 0.8 }
```

- `volume` 0–1, multiplied by the overlay's `?volume=` (default 1) and capped. `?sound=0` mutes
  all effect sounds.
- At most 4 effect sounds play at once on one overlay; the oldest is cut.
- OBS plays browser-source audio into the stream only when "Control audio via OBS" is ticked in
  the browser source: the guide and the OBS page in the studio must say so. **Not checked** in
  real OBS yet.

#### `text`

```json
{ "kind": "text", "text": { "uk": "{viewer} кидає помідор!", "en": "{viewer} throws a tomato!" },
  "style": "bubble", "at": { "anchor": "head", "dy": -0.15 }, "duration_ms": 2000 }
```

- Placeholders: `{viewer}`, `{target}` (display name on the roster), `{input}` (what the viewer
  typed, cut to 60 chars). Inserted with `textContent` only, control characters removed (today's
  `shorten`).
- Language: the overlay's language (`?lang=`, else the server's UI language).
- `style`: `caption` (today's name tag), `bubble`, `big` (screen-wide title).
- ≤ 200 chars after substitution.

### 3.4 Numbers that may be random or parameters

Any numeric field of a layer may be one of the forms below, with two exceptions: `count` and
`hit_chance` take a number or a `"$param"` but never `rand` (the server resolves them before it
rolls hits), and the number of keyframes is always fixed. The forms:

- a number;
- `{ "rand": [min, max] }`: uniform, from the effect's seeded generator, drawn **per sprite or
  projectile instance**;
- `{ "rand": [min, max], "as": "drift" }` and later `{ "use": "drift", "mul": 0.5 }`: reuse the
  same draw inside one instance (hearts drift half-way, then all the way);
- `"$name"`: a parameter (§3.6).

That is the whole expression language. No arithmetic beyond `mul`, no conditions.

### 3.5 Built-in shapes

`builtin:heart`, `builtin:tomato`, `builtin:splat`, `builtin:hammer`, `builtin:hand`,
`builtin:puff`, `builtin:star`, `builtin:sparkle`. The first five are today's SVG code moved
into a shape table; `puff`, `star` and `sparkle` are new small SVGs for transitions and hits.
Built-in sounds (maintainer's yes, 2026-12-26): `builtin:splat`, `builtin:bonk`,
`builtin:boing`, `builtin:pop`, `builtin:twinkle`, `builtin:whoosh` as a sound layer's `file`,
served at `/assets/sounds/<name>.wav`. They are made by `tools/sounds/make_sounds.py` from numbers
alone (no recording, no sample library), so they are FluxTuber's own under Apache-2.0.

### 3.6 Parameters

```json
"params": [
  { "key": "hit_chance", "kind": "percent", "default": 100,
    "label": { "uk": "Як часто влучає", "en": "How often it hits" } },
  { "key": "count", "kind": "integer", "min": 1, "max": 10, "default": 1,
    "label": { "uk": "Скільки штук", "en": "How many" } }
]
```

`kind`: `percent` (0–100), `integer` (with `min`/`max`), `number` (with `min`/`max`),
`seconds` (with `min`/`max`; stored in seconds, multiplied by 1000 when used in a `…_ms`
field). ≤ 8 params; every `"$name"` in the layers must be declared here. A rule stores overrides in `"params": { "hit_chance": 40 }`; the rule
editor shows them as sliders under the chosen effect. So one "Помідор" effect serves a cheap
reward (40 % hit) and an expensive one (100 %).

## 4. Coordinates, anchors and the drawn box

- Avatar box: the avatar element's size on the overlay (`root.offsetWidth/Height`).
- **Drawn box** (`hit_box`): the part of the avatar that has pixels. Default: computed by the
  overlay once per avatar picture set, from the alpha channel of the idle frame (frames) or the
  union of the visible parts' rectangles as shown (rigs), on an offscreen canvas downscaled to
  ≤ 128 px; cached per picture. An avatar's own `anchors.hit_box` wins. Fallback when the picture can not be read
  (tainted canvas, error): the whole box.
- Anchors inside the drawn box (fractions of it, from the top): `head` 0.18, `face` 0.30,
  `body` 0.60, `feet` 0.95, horizontally centred. An avatar may override them (§8).
- `stage`: the overlay's own size (`#stage`), for effects that use the whole screen.
- Screen-wide pieces are drawn in one fixed layer over the stage; pieces that belong to an
  avatar are children of its element, as today, so they move with it.

## 5. Stacking and limits

`stacking.mode` per effect, per target avatar:

| Mode | Behaviour |
|---|---|
| `queue` (default, today) | Waits until the previous effect on this avatar ends. |
| `together` | Starts at once, up to `max_together` (1–5, default 3) running instances on one avatar; more are queued. |
| `restart` | Stops a running instance of the same effect on that avatar, then starts. |
| `skip_if_running` | Dropped while the same effect runs on that avatar. |

- `max_waiting` 0–20 (default 5): queued instances beyond it are dropped. The server can not see
  the overlay's queue, so the overlay reports drops back (`{t:"effect_dropped", instance}` on
  `/ws`), and the rewards log shows "skipped: too many waiting".
- Costumes are a separate slot: a new costume replaces the running one whatever the mode.
- Global limits stay in the dispatcher (8 effects per 10 s, per-rule cooldown, repeat filter).
  Per-viewer limits remain plan item 8.
- Overlay budget, enforced at spawn time: ≤ 48 live effect nodes (sprites, projectiles, texts)
  per overlay; ≤ 4 sounds; spawns over the budget are skipped (one `console.warn` per effect).
- "Stop all effects" ends everything, clears queues and costumes, and the server forgets active
  costumes.

## 6. Server

### 6.1 Firing

`Dispatcher::handle` stays the decision point. When a rule fires:

1. Look up the effect (built-in or library) and its revision `rev` (16 hex digits of a 64-bit
   FNV-1a hash of the file; it only keys caches, so no hashing crate is needed).
2. Merge params: effect defaults ← rule overrides (clamped to the declared range).
3. Draw `seed: u32` from the OS generator (the standard library's `RandomState`, no new crate).
4. Roll hits: for every `throw` layer (by its index in `layers`) and every projectile
   `0..count`, `hit = next_f64(seed stream) * 100 < hit_chance`. Result:
   `hits: { "3": [true, false, true] }`. The roll uses its own stream
   (`Prng::new(seed ^ 0x9E37_79B9)`) so the overlay's draws can not shift it.
5. Send one hub event per target:
   `{t:"effect", id, instance, fluxer_user_id, effect, rev, seed, hits, params, viewer, input}`.
   `input` only when a `text` layer uses `{input}`.
6. Remember long costumes (§6.3) and log the outcome, including hits
   ("Оля → помідор: 2 з 3 влучили").

Why the server rolls: every OBS scene that shows the same friend shows the same result, the
log can say who hit, and later scoreboards need it.

**PRNG** (same in Rust and JS, test vectors in both test suites): mulberry32.

```text
state += 0x6D2B79F5; t = state
t = imul(t ^ (t >>> 15), t | 1)
t ^= t + imul(t ^ (t >>> 7), t | 61)
return ((t ^ (t >>> 14)) >>> 0) / 4294967296
```

The overlay draws in a fixed order: for each layer in order, for each instance, for each
random field in the order they appear in the JSON. `serde_json` with `preserve_order` is
**not** needed: the overlay only reads the file, the server does not draw positions.

### 6.2 Library and API

Folder `effects/` in the data dir: `<id>.fluxtuber-effect` per user effect. Built-ins are
read-only; "Зробити копію" makes an editable copy with a new id.

| Request | Does |
|---|---|
| `GET /api/effects` | List: `id`, `name`, `icon`, `builtin`, `rev`, `weight` (§7), `used_by` (rule ids). |
| `GET /api/effects/{id}` | `effect.json` of that effect. |
| `GET /api/effects/{id}/media?path=` | A picture or sound from the file, sniffed content type, `nosniff`, short `Cache-Control`; the manifest's `ETag` is the `rev`. |
| `POST /api/effects/import` | Import a file (content type `application/x-fluxtuber-effect`, like avatar uploads, against cross-site posts). Renames a clashing id, built-ins included (`tomato-2`). `POST /api/effects` stays the test button that plays an effect. |
| `PUT /api/effects/{id}` | Save from the editor: multipart-free body = the whole zip. Refused for built-ins. |
| `DELETE /api/effects/{id}` | Refused while rules use it (`409 effect_in_use` with `rules`), so the window can offer "Замінити в правилах на…". Deleted files go to `effects/.trash/` for undo (plan item 8) and are purged after 7 days, at start. |
| `GET /api/effects/{id}/file` | Export (`Content-Disposition: attachment`). |
| `POST /api/effects` (test button) | Plays an effect now on one person or everyone on stream. Body: `effect`, optional `fluxer_user_id`, `params` and `force: "hit"\|"miss"\|"random"`. |

Every write validates with `fluxtuber_format::effect::read` first; errors are codes the window
translates (`bad_effect_id`, `missing_media`, `media_too_big`, `too_many_layers`, …), like the
importer's `WarningCode`.

### 6.3 Long costumes survive reloads

`ActiveCostume { instance, fluxer_user_id, effect, rev, seed, layer_path, ends_at }` kept in
memory (not on disk: a restart of the server ends costumes, which is the expected "fresh start").
On `/ws` connect the server sends `{t:"effects_active", items:[…, remaining_ms]}`; the overlay
re-applies only the costume layers. Expired entries are dropped on a 1 s timer only while the
list is not empty.

### 6.4 Per-person costume choices

`redeems.json` gains `costume_overrides: { "<effect id>": { "<fluxer id>": { "costume": "frog" } } }`
(or `"skip": true`). Rehoming instances rewrites the keys like the roster (`rehome`). The
"Аватари" page shows, per person, the costume effects and a picker filled from that person's
avatar costumes.

## 7. Speed and memory (R31)

- The overlay keeps its own `requestAnimationFrame` loop untouched; effects add **no** per-frame
  JavaScript. Every movement is a Web Animations API animation of `transform` and `opacity`
  (compositor-only), as today. Throw paths are turned into keyframes once at spawn: 9 samples of
  the arc are enough for a smooth curve at 60 fps with `linear` between them.
- `will-change: transform` only on live nodes; nodes are removed when they finish.
- Media are fetched once per `rev` into `Blob` object URLs, **preloaded** when the overlay starts
  and when rules change (only effects used by enabled rules), and revoked when no rule uses them.
- `filter` costumes cost a compositing pass of one element while they last; fine on a GPU, noted
  in the editor's weight as "середньо".
- **Weight** shown in the library and the editor, computed by the server from the file:
  - light: ≤ 12 live nodes at peak, animated media ≤ 16 megapixels decoded, no filter;
  - medium: ≤ 32 nodes, ≤ 40 megapixels, or a filter;
  - heavy: above that, up to the hard limits; the editor explains which layer makes it heavy
    ("GIF помідора 800×800 і 60 кадрів: зменште до 256 px").
- Studio side: the editor's preview draws static first frames on an iced `canvas` and subscribes
  to `window::frames()` only while the preview plays (rust-iced-gui §5).
- Measurement before calling it done (same method as the README measurements): 8 tomato throws in
  10 s with a 1 MiB GIF, 3 throws × 3 avatars, one 60 s costume. Target in headless Chromium:
  main-thread share ≤ 5 % during the burst, back to ≤ 0.2 % within 2 s after, JS heap ≤ 10 MB,
  no node or object URL left behind (count before and after).

## 8. What the avatar format needs (coordinate with the avatar-format plan)

The avatar plan (`docs/PLAN-PNGTUBER.md`) includes costumes and states. This spec needs only two
optional fields; the exact shape should follow that plan:

- `costumes`: named alternatives of the avatar. Proposal: `[{ "name": "frog", "avatar": { …same
  as the top-level `avatar`, frames or rig… } }]`, or for rigs `{ "name": "frog", "parts": { part
  id → picture } }`. ≤ 16 costumes. Effects refer to them by `name`.
- `anchors`: `{ "head": {"x":…, "y":…}, "face": …, "body": …, "feet": …, "hit_box": {"x","y","w","h"} }`
  in canvas pixels, all optional, overriding §4's guesses. The studio's avatar page gets a
  "Куди влучати" step where the person drags these points on the picture.

Both are optional fields, allowed in version 1 while FluxTuber is alpha (FORMAT.md). Until they
exist, `from: "avatar"` costumes use `fallback`, and anchors use the drawn-box guesses.

## 9. Settings window (iced studio)

### 9.1 Where it lives

"Нагороди" gets two tabs: **«Правила»** (the rule editor being moved now) and **«Ефекти»**.
The rule editor's effect field becomes a picker with icon and name, a "Перевірити" button and the
effect's params as sliders.

### 9.2 Effects library («Ефекти»)

- Grid of cards: icon (first frame), name, weight badge (легкий / середній / важкий), "built-in"
  mark, rules that use it ("у 2 правилах").
- Buttons per card: «Перевірити на сцені» (plays on the overlay: person picker, and for throws
  «влучити / промахнутися / як випаде»), «Змінити» (copy first for built-ins: «Зробити копію і
  змінити»), «Експорт», «Видалити» (button turns into «Точно видалити?»; afterwards «Скасувати»
  for 10 s).
- «Новий ефект» opens the wizard; «Імпорт» opens a file picker; dropping a `.fluxtuber-effect`
  on the window imports it (as avatar files do today).
- Empty library is never empty: the 8 built-ins are always there.

### 9.3 Wizard («Просто»)

Every step: one question, big choice cards with a small picture, «Далі» / «Назад»,
Escape asks «Вийти без збереження?». The preview pane on the right replays the effect on the
streamer's own avatar after every change.

1. **Що має статися?** Cards: «Щось летить в аватара», «Аватар перевдягається», «Щось
   з'являється», «Аватар рухається», «Лише звук і напис». (One card starts one template; the
   manual mode adds more layers later.)
2. **Картинка.** Drop or pick a file (GIF, APNG, WebP, PNG), or pick a built-in. The window shows
   its size and weight and offers «Зменшити» for still pictures over 512 px (re-encoded as PNG).
   Animated pictures over the limits are refused with the reason; under the limits but heavy get
   a warning.
   - Throw: second picture «Що лишається після влучання» (built-in splat, own picture, or
     «нічого»).
   - Costume: «Однаковий костюм для всіх» (1–4 pictures: always / talking / blinking /
     talking and blinking, roles guessed from file names like the web editor does) or «Кожен у
     свій костюм з файла аватара» (name of the costume; people without it get the shared
     pictures or nothing).
3. **Як саме.**
   - Throw: «Звідки летить» (звідусіль / зліва / справа / згори / з боку від аватара), «Куди
     цілиться» (голова / обличчя / тіло / будь-куди), «Як часто влучає» slider with words
     (завжди 100 %, часто 75 %, через раз 50 %, рідко 25 %), «Скільки штук» 1–10, «Що робить
     аватар від удару» (хитається / відлітає / сплющується / крутиться / нічого), «Коли
     промах» (пролітає мимо / падає поруч / аватар ухиляється).
   - Costume: «Як довго» (30 с / 1 хв / 5 хв / 15 хв / поки не зніму), «Як перевдягається»
     (одразу / плавно / у хмарці диму).
   - Appear: «Де» (над головою / на обличчі / навколо / по всьому екрану), «Скільки», «Як
     рухається» (стоїть / злітає вгору / падає згори / кружляє).
   - Motion: preset cards with a «Сила» slider.
4. **Звук і напис** (optional): file picker for a sound, volume slider; text with ready buttons
   «{глядач}», «{на кого}», «{що написав}».
5. **Назва і перевірка.** Name (filled from the picture's file name), «Перевірити на сцені»,
   «Зберегти», and «Зберегти й прив'язати до нагороди», which opens «Правила» with a new rule
   for this effect.

Presets are editor templates that write ordinary layers; the format has no preset names, so an
effect made by the wizard opens unchanged in the manual mode.

### 9.4 Manual mode («Вручну»)

Opened per effect with «Вручну» (maintainer's rule: easy and manual side by side for every item, not
a global mode).

```text
┌ Назва  [Помідор       ]  вага: легкий   [Перевірити на сцені] [Зберегти] ┐
├ Шари ─────────────┬ Часова шкала ──────────────────────────────────────────┤
│ ▸ Кидок: помідор  │ 0 ─────── 500 ─────── 1000 ─────── 1500 мс             │
│   ├ Влучання      │ ███████▌                                                │
│   │  ├ Пляма      │          ▕██████████████▏                               │
│   │  └ Відхил     │          ▕████▏                                         │
│   └ Промах        │          ▕██▏                                           │
│ + Додати шар      │                                                         │
├ Властивості вибраного шару ──────────────┬ Перегляд ───────────────────────┤
│ Звідки: [звідусіль ▾]  Куди: [обличчя ▾] │  (canvas: avatar, path, hit box) │
│ Влучає: [──●────] 60 %   Політ: 480 мс   │  [▶] [■]  ──●────── 620 мс       │
│ ▸ Додатково                              │  ( ) влучання  ( ) промах        │
└──────────────────────────────────────────┴──────────────────────────────────┘
```

- **Layers** tree: nested `on_hit` / `on_miss` children, drag to reorder (or «Вгору»/«Вниз»),
  switch on/off, duplicate, delete. «+ Додати шар» lists the six kinds with one-line
  explanations.
- **Timeline**: an iced `canvas` program; bars can be dragged (start) and resized (duration);
  the same values are editable as numbers in the properties panel; arrow keys move the selected
  bar by 10 ms, Shift by 100 ms. Times inside `on_hit`/`on_miss` are drawn after the impact mark.
- **Properties**: only the fields of the selected kind; everything rare under «Додатково»;
  every value that may be random has a «випадково від…до» switch; params appear as «Дозволити
  міняти в правилі» switches next to the fields that can become `$param`.
- **Preview**: draws the avatar's first frame, sprite first frames, the throw path as a dotted
  curve, the drawn box and the aim spread; scrubber and play/stop; «влучання / промах» radio for
  previewing either branch; «Інше випадкове» re-rolls the seed. The preview is for placement;
  «Перевірити на сцені» shows the real animation (GIFs animate only there).
- **Undo/redo**: Ctrl+Z, Ctrl+Shift+Z by physical key (works in the Ukrainian layout); 100 steps.
- **Escape** closes the editor, asking first when there are unsaved changes (R33).
- **Guards**: missing picture, a layer longer than 30 s, too many nodes at the peak, a `throw`
  with no visible result on hit or miss («Нічого не станеться при промаху: так і треба?»),
  each in plain words next to the field, with a fix button where possible. Errors from the server
  get «Скопіювати опис для ШІ» (no paths, no tokens).
- The window rules of CONTRIBUTING.md apply: no shadows, one-line button labels, names through
  `widgets::short`, scrollbars in their own lane, and new steps in `scripts/window-check.sh`
  for the library, the wizard and the manual editor (0 pixels differ from a full repaint).

### 9.5 Picture decoding in the window

The studio has `png` only. First frames of GIF and WebP need decoders: `gif` and `image-webp`
(both pure Rust). They are new dependencies: check licence, size and maintenance, pin with `=`,
and say so in the report. APNG's default image comes from `png`.

## 10. The 8 built-ins in the new format

Files: `builtin/{shake,spin,jump,grow,hearts,tomato,bonk,pet}.json` next to this spec. They copy
today's numbers from `assets/effects.js` (durations, keyframes, offsets, sizes). Where today's
code positions a sprite by its top-left corner, the files use the equivalent centre or pivot.

Small, deliberate differences (say so in docs/STATUS.md; visual check before deleting the old code):

- tomato: the splat appears at the impact point the throw computed, which is the same
  `(0.5, 0.3)` of the box because the built-in aims at a fixed point with no spread. The
  avatar's wobble on impact is now `mirror: "flight"` instead of a precomputed sign: same result.
- tomato's flight is a smooth curve (9 samples) instead of today's two straight segments
  through the top point; start, top and end points are the same.
- tomato's `hit_chance` is a param with default 100, so a rule can make it miss; only then the
  new miss branch (a small dodge) is seen.
- hearts: drift is a random value reused at the half-way keyframe (`as`/`use`), as the code does.

Two extra examples show the new blocks: `examples/gif-tomato-rain.json` (a user GIF thrown from
random edges, 3 pieces, 60 % hit, splat that sticks, direction-aware knockback, dodge and
«Промах!» on a miss, sound) and `examples/frog-costume.json` (a one-minute costume, the avatar's
own "frog" costume when it has one, shared pictures otherwise, smoke puff).

`tools/check_effects.py` is an independent checker of these files against the rules of §3; it
runs with plain Python 3 (`python3 -I tools/check_effects.py builtin examples`).

## 11. Tests

- `fluxtuber-format::effect`: reading and every limit (one test per error code), unknown-field
  tolerance, newer `format_version`, zip limits shared with the avatar reader, sniffing of every
  media kind, the 8 built-ins parse.
- Property tests: the validator never panics on random JSON
  values of the right shape; a saved and re-read effect equals the original.
- `cargo fuzz` target for `effect::read` on arbitrary bytes run 10 min
  before the stage is pushed.
- Rule migration: an old `redeems.json` (from a fixture) loads, fires `tomato`, saves unchanged
  except for new defaults.
- Dispatcher: hit rolls are reproducible for a fixed seed; params are clamped; unknown effect →
  `Skipped::NoEffect`.
- PRNG: the same 10 test vectors in Rust and in Node (`tools/effects/prng_check.js`).
- `tools/effects/effects_check.js` (fake DOM): every built-in creates the same number of
  animations and nodes as the old builders did, nodes are removed at the end, queue modes,
  `max_waiting` drop reports, the node budget.
- Headless Chromium (`tools/browser/`): each built-in at fixed seeds, screenshots at 3 moments,
  compared with screenshots of the old builders before they are deleted (tolerance for
  anti-aliasing); a GIF throw on 2 avatars, a hit and a miss; a costume survives an overlay
  reload; sound element created (no audio device needed).
- Studio: screenshot mode for the library, each wizard step and the manual editor, both
  languages, both themes, 420 px wide; window-check steps.

## 12. Implementation order (each slice ends with `check.sh` green and a push)

1. **Format** (done 2026-12-19, without the zip container, which moved to slice 3):
   `fluxtuber-format::effect` types, reader, validator, limits, error codes; the 8 built-ins
   compiled in; `EffectId` in rules with migration test. No visible change.
2. **Overlay interpreter** (done 2026-12-19; the overlay reads built-in files from
   `GET /api/effects/{id}` and gets a per-play `seed` from the server, both taken early from
   slice 3; the drawn box is still the whole avatar box): `assets/effects-core.js` (pure: PRNG, number resolution, throw path
   to keyframes, drawn box from alpha, stacking queue; testable in Node) and `assets/effects.js`
   (DOM, budget). Built-ins compared with the old builders, then the old builders deleted.
3. **Server**: library folder, `/api/effects*`, hit rolls, seed, params, long costumes,
   effects log with hits, test-play. Done 2026-12-19: the `.fluxtuber-effect` reader and writer
   (`effect::container`), the library folder with import, replace, delete to the trash, export,
   the list and media routes, and the control page and window naming effects from the list.
   Then (same day) the hit rolls (`effect::roll`, mulberry32 shared with the overlay), rule
   `params` clamped at play time, and trying an effect with `force` on `POST /api/effects`
   (the test button) instead of a separate `/test` route. Still open: long costumes, the log
   with hits, weight and the header checks of pixels and sound length.
4. **Studio library + wizard** (throw, costume, appear, motion), rule picker with params.
   First part done 2026-12-19: an «Ефекти» page in the menu (not a tab of «Нагороди») with
   every effect, «Спробувати» with a person and hit/miss choice, «Зберегти файл», «Видалити»
   with a second press, adding a file by button, drop or path; knob sliders in the rule
   editor. Then the wizard «Новий ефект» for throws, things that appear and movements
   (`effect_template.rs` writes ordinary layers; every combination is checked by a test).
   Then the «Лише звук і напис» card, step 4 (sound, volume, text with «+ глядач», «+ на
   кого», «+ що написав глядач»; the overlay now gets `target` and the server sends `input`),
   and «Зробити копію» (a copy named «… (копія)» / «… (copy)»; changing it waits for the
   manual editor). Still open: the costume card (needs slice 6), the live preview pane,
   weight badges and icons.
5. **Studio manual editor** (layers, timeline canvas, properties, preview, undo).
   First part done 2026-12-19: «Змінити» on the streamer's own effects opens the editor on the
   «Ефекти» page. The layer tree (`fx_layers.rs`, on the manifest JSON, so unknown fields stay)
   with «Вище»/«Нижче», on/off, «Дублювати», «Видалити» and «Додати шар» at the top level or
   into a throw's «при влучанні» / «при промаху»; the selected layer's fields (words, numbers
   that also take `$knob` or `{"rand":[a,b]}`, pictures and sounds from a list) and the whole
   layer as JSON with «Застосувати»; the effect's name in the window's language; undo and redo
   (100 steps, typing into one field is one step, Ctrl+Z / Ctrl+Shift+Z by physical key);
   the checker's problems listed in its words, and «Зберегти» only while there are none
   (`PUT /api/effects/{id}`); Escape asks once when something is unsaved. The timeline is a
   sketch of bars without the canvas feature (no new iced feature): no dragging yet. Still
   open: dragging on the timeline, the preview pane, «випадково від…до» switches and «Дозволити
   міняти в правилі», guards with fix buttons, «Скопіювати опис для ШІ», window-check steps for
   the editor (the check's data has no own effect yet).
6. **Avatar side** with the avatar-format plan: `costumes`, `anchors`, «Куди влучати».
   First part done 2026-12-19: `costumes` and `anchors` in the avatar file (FORMAT.md,
   `fluxtuber-format::costume`, at most 16 costumes, frames for frame avatars, frames or part
   pictures for rigs, points and the hit box on the canvas). The overlay aims at the avatar's
   own points and hit box when it has them (`assets/costumes.js` gives them to the planner),
   and costume layers now play: the avatar's own costume by name, the effect's pictures as
   fallback or source, rig part pictures by id or name, colour filters; cut, fade or puff;
   one costume per avatar, outliving the effect, taken off by its timer or «Зупинити все».
   Then «Куди влучати» on the Avatars page: the avatar drawn at rest on an iced canvas
   (`avatar_pose.rs` places rig parts the way the overlay does), the four points placed by a
   click or dragged, the hit box drawn by a drag, grey guesses that follow the box, undo and
   redo, saved with `PUT /api/avatars/{id}/anchors`. Then «Костюми» on the Avatars page: the
   avatar's costumes with a small picture and «Видалити», and a form to add one from pictures
   drawn elsewhere (silent picture required, talking and blinking optional, or for rigs
   pictures for chosen parts); the whole file goes back with `PUT /api/avatars/{id}/file`
   (`GET` gives it). Then the wizard's «Костюм» card: the costume's name
   in the avatars, how long (10 s to 30 min, or until «Зупинити все»), how it comes and goes,
   and an optional own picture for avatars without that costume. Then the server remembers
   worn costumes in memory (`roll::costume_ms` from the play's knobs and hits; `GET
   /api/costumes` with what is left; «Зупинити всі ефекти» forgets them), and the overlay puts them
   back at once after a reload or a roster change. Per-person costume choices (§6.4) are in:
   `redeems.json` keeps `costume_overrides`, `PUT`/`DELETE /api/redeems/costumes/{effect}/{person}`
   set them, every play carries the person's choice to the overlay (also after a reload), and
   the Avatars page in «Вручну» offers one list per costume effect. The drawn box (§4) is
   measured by the overlay when the avatar file has none (`costumes.js`, `autoDrawn`): parts by
   their rectangles, frames by their see-through pixels on a copy at most 128 px wide.
7. **Sound and text layers**, `?sound=`/`?volume=` link options,
   OBS audio note. Done 2026-12-21: the overlay reads `?sound=0` and `?volume=` (0 to 1) and
   hands them to the player; the «OBS» page has a sound switch and a volume slider that go
   into the link, and the OBS guide and page say to tick «Control audio via OBS».
8. **Measurements** (§7), guide `docs/guide/effects.uk.md` / `effects.md`, FORMAT.md section
   for `.fluxtuber-effect`, REQUIREMENTS row, docs/STATUS.md. Done 2026-12-21: both guides,
   the FORMAT.md pointer, the REQUIREMENTS row and STATUS. The weight (§7) is in too:
   `effect::weigh` counts live pictures at the peak (every layer as if they overlapped, counts
   at the top of their range, a throw's larger branch per projectile) and decoded animated
   megapixels from the picture headers alone (`effect::picture_size`, PNG/APNG, GIF, WebP);
   the server adds it to every effect summary and the «Ефекти» page shows it with the heaviest
   picture or layer; the editor shows it for the unsaved state under the check line. The
   headless-browser measurement is in too (`tools/browser/effects_load.js`, 2026-12-21,
   Chromium 124 without a GPU): three picture avatars, eight throws of a 1.4 MiB animated GIF
   in ten seconds and a 60 s colour costume took 2.0 to 2.3 % of the main thread during the
   burst, 0.25 to 0.33 % two seconds after (0.17 to 0.53 % at rest, from blinking), 2.4 MB of
   JS heap, and left no page element or object URL behind.

## 13. Open questions (only those the maintainer decides)

- Built-in sounds, answered 2026-12-26: yes, under a free licence (see §3.5 above).
- «Поки не зніму» costumes, answered 2026-12-26: the streamer chooses. A rule's mood action
  `take_off` takes the worn costume off (`POST /api/people/{id}/costume/off` does it by hand), so
  a reward, a chat command, a SyrnykCast donation or nothing but the streamer can take it off.
- Should a miss sometimes hit **another** avatar standing next to the target (fun on group
  streams, but it may surprise friends)? Default in this spec: no.
