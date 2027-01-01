# The `.fluxtuber` avatar file, version 1

One file holds a whole avatar, so a friend can draw a character once and send it to any
streamer. The reference reader and writer is the `fluxtuber-format` crate; an independent
encoder and checker live in `tools/format/`.

## Container

A standard **zip** archive. Entries:

| Entry | Content |
|---|---|
| `fluxtuber.json` | The manifest, UTF-8 JSON. Writers put it first. |
| `images/<name>` | Pictures: PNG (also APNG), GIF or WebP, recognised by their first bytes. |

Nothing else is allowed. Picture names: `images/` followed by ASCII letters, digits, `-`, `_`,
`.` and `/`; no empty or dot-starting segment, at most 200 bytes.

Limits (readers enforce them on the real decompressed size): file ≤ 64 MiB, manifest ≤ 1 MiB,
each picture ≤ 32 MiB, all entries together ≤ 256 MiB, ≤ 1024 entries.

Writers should store pictures without compression (they are compressed already), deflate the
manifest, write pictures in name order and use a fixed timestamp, so the same avatar always gives
the same bytes.

## Manifest

```json
{
  "format": "fluxtuber-avatar",
  "format_version": 1,
  "name": "Сирник",
  "author": "optional",
  "owner_fluxer_id": "optional decimal Fluxer user ID",
  "canvas": { "width": 1080, "height": 1080 },
  "avatar": { "kind": "frames", "...": "..." },
  "effects": { "...": "..." },
  "costumes": [ "optional, see below" ],
  "anchors": { "...": "optional, see below" }
}
```

- `format` must be `fluxtuber-avatar`; `format_version` must be 1. A reader that sees a bigger
  version reports "made by a newer FluxTuber" before looking at anything else.
- Unknown fields are ignored inside version 1. A change that old readers would misread needs
  version 2. While FluxTuber is in alpha (before 0.1.0) version 1 may still gain optional fields
  such as `flip_x` and `chroma_key`; from 0.1.0 on it is frozen.
- `name`: 1–100 characters. `canvas`: 1–8192 pixels per side.

### `avatar.kind = "frames"`

`idle` and `talk` are required picture paths; `blink` and `talk_blink` are optional. Every frame
is drawn over the whole canvas.

`muted` and `deafened` are optional too. While the owner's microphone is off in voice, `muted` is
drawn instead of every other frame; while their sound is off, `deafened` is drawn, or `muted`
when there is no `deafened`. Without them the normal frames are shown. Older readers ignore both.

`scream` is optional: while the avatar screams (see `effects.scream`) it is drawn instead of
`talk` and `talk_blink`. Muted and deafened pictures still win over it.

### `avatar.kind = "rig"`

`parts`: 1–512 parts. Each part:

| Field | Default | Meaning |
|---|---|---|
| `id` | required | Unique, 1–64 characters. |
| `name` | `""` | Shown in the editor. |
| `parent` | none | Id of the parent part; none = root. No loops. |
| `image` | none | Picture path; none makes a folder. |
| `normal_map` | none (not written) | A normal map for the picture: a path to a PNG the same size as `image`, whose red, green and blue say which way each pixel faces (red to the right, green up, as in OpenGL; 128, 128, 255 faces the viewer). With one, the avatar's light lights a pixel only as far as it faces the light, which lies in the picture's plane; without one, the light lights the whole part evenly. Older readers ignore it. |
| `x`, `y` | 0 | Pivot position relative to the parent's pivot, canvas pixels. |
| `pivot_x`, `pivot_y` | 0 | Pivot inside the picture, pixels from its top-left. |
| `rotation_deg` | 0 | Clockwise; children rotate with the parent. |
| `scale` | 1 | > 0; children scale with the parent. |
| `z` | 0 | Bigger is drawn on top. |
| `mouth` | `any` | `open` = only while talking, `closed` = only while silent. |
| `eyes` | `any` | `open` = only while not blinking, `closed` = only while blinking. |
| `mic` | `any` | `open` = only while the microphone is on, `closed` = only while it is off. Sound off counts as microphone off. |
| `sound` | `any` | `open` = only while the owner hears the call, `closed` = only while their sound is off. |
| `scream` | `any` | `open` = only while screaming (see `effects.scream`), `closed` = only while not. While the avatar screams, a talking mouth (`mouth: open` with `scream: any`) is hidden when the avatar has a part with `scream: open`, so the scream mouth takes its place; without such a part the talking mouth stays. |
| `vowel` | none (not written) | A mouth drawn for one vowel: `a` (wide open, as in "father"), `i` (spread, "see"), `u` (small and round, "blue"), `e` (half open, "bed") or `o` (round, "more"). Usually with `mouth: open`. While the person talks and the source hears that vowel (the microphone page), it shows in place of the plain talking mouth (`mouth: open` with no `vowel`), and the other vowel mouths hide. A vowel the avatar has no mouth for, or talk with no vowel heard (Fluxer voice), shows the plain talking mouth; an avatar with only vowel mouths then shows its `a` mouth, or its first. A scream mouth (`scream: open`) takes the place of vowel mouths too. Older readers ignore the field, so such a mouth shows with the other talking mouths there. |
| `wobble` | none | `x_amp`, `x_freq`, `y_amp`, `y_freq` (pixels, cycles per second). |
| `hop` | none | A hop when speech starts: `height_px` (0 to the largest canvas side), `squash` (0 to 0.9, how much the picture squashes at the top), `duration_ms` (1 to 5000, default 250). Children hop with the part; older readers ignore it. |
| `spin` | none | Constant turning about the pivot: `deg_per_s` (−3600 to 3600, negative turns the other way). Children turn with the part. |
| `rock` | none (not written) | The part rocks back and forth about its pivot, like a pendulum or an earring: it turns by up to `deg` degrees each way (−90 to 90, negative starts the other way) along a sine, once there and back every `period_ms` (100 to 60000, default 2000). Children rock with the part. The pivot may lie outside the picture, so a part can hang from a point above it. Older readers draw the part still. |
| `breathe` | none | Size going up and down along a sine: `amount` (0 to 0.5 of the size), `period_ms` (100 to 60000, default 3000). Children follow. |
| `drag` | none (not written) | The part trails behind, like hair or a tail: wherever the avatar's jump, its shaking or a parent's sway would put it, it gets there a moment later, closing about two thirds of the gap every `follow_ms` (10 to 5000, default 150). `stretch` (0 to 10, default 0) makes the picture longer and a little narrower while it is behind: by `stretch` of its height for every 100 canvas pixels of lag, at most 0.6 of it. `turn` (−360 to 360, default 0, not written when 0) turns the part while it is behind: by `turn` degrees for every 100 canvas pixels of lag across plus down, at most 90 degrees either way; its children turn with it. `turn_min` and `turn_max` (−90 to 90, not written when unset) narrow that to their own limits, one each way, such as a tail that swings far back and barely forward; `turn_min` may not be above `turn_max`. `ignore_jump` (default false, not written when false) keeps the avatar's jump from making the part trail: it goes up and down with the avatar as if fixed, while shaking and its parents' sway still leave it behind. `spring` (0 to 0.95, default 0, not written when 0) makes it springy: it is pulled towards where it belongs and swings past and back before it settles, the more the higher the number; with 0 it only catches up. `stay` (default false, not written when false) keeps the part where it belongs: it only turns and stretches as far as its lag would make it, which tilts hair or a ribbon with the avatar's speed without it falling behind; its children stay too. Children follow the trailing part; older readers ignore it. |
| `bend` | none (not written) | The part bends along its length, like a tail, hair or a rope. The picture is cut into `segments` pieces (2 to 16, default 6) from the pivot towards the farthest edge of the picture, so the pivot belongs at the root; the part on the near side of the pivot stays as drawn. Each joint is a damped spring towards the direction of the piece before it: `stiffness` (0.1 to 100, default 20) is how quickly it swings back, about `stiffness / 10` swings a second; `damping` (0 to 1, default 0.5) how quickly the swinging dies down, 1 coming back without swinging past; `gravity` (−1 to 1, default 0) how much it sags, negative floating up; `max_deg` (1 to 90, default 45) the most one joint bends from the one before; `curl_deg` (−45 to 45, default 0) how much each joint bends at rest. `wag` (optional) swings the root `deg` degrees either way (0 to 90) once every `period_ms` (100 to 10000, default 1000), like a wagging tail. The part lags and swings when the avatar jumps, shakes or a parent sways. Sprite sheets and clipped parts are drawn straight. Older readers draw it straight. Optional `end_at`, another part's id, not written when unset: the far end is tied to that part's pivot, like a rope between two parts, and the part stretches straight when that pivot is farther away than the part is long. |
| `hit` | none (not written) | The part is knocked back when a thrown thing in an effect hits the avatar, like a hat that a tomato bumps: it is pushed `push_px` canvas pixels away from the thrower (0 up to the canvas's longest side, default 12) and turned `turn_deg` degrees away from it (−90 to 90, default 0), then comes back, all in `duration_ms` (50 to 3000, default 400). Parts hanging from it are pushed with it but not turned. A miss knocks nothing. Older readers ignore it. |
| `look` | none (not written) | The part looks where the streamer looks: it moves `x_px` canvas pixels sideways and `y_px` up or down, and turns `turn_deg` degrees (−90 to 90), when the point it follows is at the edge, less nearer the middle. The point runs from −1 to 1 each way: the head as a face tracker sees it, or the mouse pointer on the screen, whichever the streamer chose (`/api/face`). A negative number moves the other way, as for something behind the face. All three default to 0; the moves are up to the canvas's longest side. `follow_ms` (10 to 5000, not written when unset) makes the part get there a moment later, closing about two thirds of the way every `follow_ms`, like a head that turns after the eyes. `tilt_deg` (−90 to 90, not written when 0) turns it as the point goes down, and the other way as it goes up, on top of `turn_deg`. `round` (not written when off) keeps the point inside a circle, so at a corner the part goes only as far as at a side. `grow_x` and `grow_y` (−0.9 to 2, not written when 0) make the part that share bigger when the point is at the right side and at the bottom, smaller at the left and at the top; with `grow_even` (not written when off) the part grows by how far the point is from the middle, whichever way it goes. Parts hanging from it move with it. Older readers ignore it. |
| `twist` | none (not written) | The picture leans from side to side on its own, like a plant in the wind: each row turns round the point `x`, `y` (shares of the picture's width and height from its top left corner, 0.5 each by default), the top row by up to `deg` degrees (−90 to 90, negative starts the other way), the bottom row not at all, once there and back every `period_ms` (100 to 60000, default 2000). The turn is in shares of width and height, so a tall picture leans without growing wider. Not drawn on a part that bends or plays a sprite sheet of several frames. Older readers draw the picture still. |
| `clip` | `false` (not written) | `true`: the picture is drawn only where its parent's picture is (not see-through), like a clipping mask in a drawing program: a pattern on a shirt, a blush on a cheek. Ignored when the parent has no picture or is a sprite sheet; older readers draw the part whole. |
| `clip_to` | `[]` (not written) | Ids of other parts (up to 16): the part is drawn only where the first of them that shows is drawn, like a clipping mask made from any part, not only the parent; `clip` is then not looked at. When none of them shows, the part is not drawn. Older readers draw the part whole. |
| `clip_invert` | `false` (not written) | With `clip` or `clip_to`: the part is drawn only where the mask is not, like a hole cut out of it; when no mask part shows, the whole part is drawn. |
| `flip_x`, `flip_y` | `false` | Mirror the picture around its own centre; children are not mirrored. |
| `opacity` | `1` | How see-through the picture is, from `0` (not seen) to `1` (as drawn); children keep their own. |
| `ignore_bounce` | `false` (not written) | `true`: the part, and every part hanging from it, stays where it is while the whole avatar jumps (`effects.bounce_on_talk`), like a desk or a microphone in front of the character. It still shakes when the avatar screams. |
| `tint` | none (not written) | A colour the picture is multiplied by, written `#rrggbb`. White keeps the picture as drawn, so one grey picture can be coloured differently in each part. |
| `rainbow_ms` | none (not written) | The picture goes round the rainbow: it is multiplied by a pure colour whose hue starts at red and turns once every this many milliseconds (500 to 120000). It takes the place of `tint` while set. |
| `sheet` | none (not written) | The picture is a sprite sheet: `{"columns": 4, "rows": 1, "fps": 8}` cuts it into 4 × 1 equal frames, counted left to right, then top to bottom, and plays them 8 a second. `"once": true` stops on the last frame; `"restart": true` plays from the first frame again each time the part appears, like a mouth that opens when speech starts (otherwise the sheet keeps its own time while hidden; older readers do that); `"fps": 0` stands on `"frame"` (counted from 0). The part is placed by one frame, so its pivot is inside a frame. Up to 64 columns or rows, 256 frames and 60 frames a second. |
| `blend` | `"normal"` | How the picture mixes with the parts drawn under it: `normal`, `multiply` (shading), `screen` (soft light), `add` (glow, also called Linear Dodge) or `overlay`. The importers keep these from Krita, OpenRaster and PSD layers. |

A hidden parent hides its children. `mic`, `sound` and `scream` are left out of files when they
are `any`, and older readers ignore them, so such parts are then always shown.

### `effects`

All optional; a missing `effects` object gives the defaults shown.

| Field | Default | Meaning |
|---|---|---|
| `bounce_on_talk` | `{"height_px": 12, "duration_ms": 250}` | Jump while talking. `null` = off. Optional `kind`: `start` (default, not written: one jump when speech starts), `rhythm` (a jump every `duration_ms` while talking) or `loudness` (the avatar rises with the voice, up to `height_px` at full loudness; needs a source that reports loudness, such as the `/mic` page, and jumps once at the start with others). Optional `shift_px` (−1000 to 1000), `turn_deg` (−90 to 90) and `grow` (−0.9 to 2), not written when 0: at the top of the jump the avatar also moves that far sideways, turns that far round the middle of its bottom edge and grows by that share, less on the way up and down. |
| `brighten_on_talk` | `null` | Brightness while talking, 0–4. |
| `dim_when_silent` | `0.6` | Brightness while silent, 0–4. `null` = off. |
| `blink` | `{"interval_ms": 4000, "duration_ms": 150}` | Average gap and length of a blink. |
| `scream` | `null` (not written) | Screaming when the voice is very loud: `{"level": 0.75, "shake_px": 4}`. `level` (0–1) is the loudness from which the avatar screams, on the scale of the `/mic` page: 0 where talking starts, 1 at full. While screaming it shows its scream picture or parts and shakes by up to `shake_px` (0–200) canvas pixels, and it keeps screaming for 300 ms after the voice drops below `level`. Sources that do not report loudness, such as Fluxer voice, never scream. |
| `bounce_on_mood` | `false` (not written) | `true`: the avatar jumps once when its expression or a toggle changes, as high and as long as `bounce_on_talk`, or a small usual jump when that is off. |
| `squish_on_blink` | none (not written) | The whole avatar squashes when it blinks and springs back: its height drops to 1 / (1 + s), rises to 1 + s in a quarter of a second and settles back in a tenth, towards its bottom edge. `s` is above 0 and at most 0.5. |
| `pixel_art` | `false` (not written) | `true` for pixel art: every picture keeps sharp square pixels when the avatar is scaled up or down, instead of being smoothed. |
| `light` | none (not written) | A light shining on the avatar, like a lamp beside it: `{"x", "y"}` where its middle is in canvas pixels (it may be off the canvas, up to 20000 either way), `radius_px` how far it reaches (1 to 20000, default 500: full out to a quarter of that, then fading to nothing at it), `color` (`#rrggbb`, default white), `energy` (0 to 16, default 1) and `blend`: `add` (default, not written: the light's colour times its energy times the part's own colour is added), `subtract` (taken away) or `mix` (painted over, as much as reaches). It lights every part of a rig except clipped parts and sprite sheets of several frames, worked out once where the part is and again when the part moves well away. An expression can bring its own (`light`) or turn it off (`light_off`). Older readers draw no light. |
| `outline` | none (not written) | A line round the whole avatar, like a sticker's edge: `{"color": "#rrggbb", "width_px": 4}` (0.5 to 50 canvas pixels; white and 4 by default). It goes round the avatar's pictures together, not round each part, and stays bright while the avatar is dimmed. Older readers draw none. |
| `shadow` | none (not written) | A soft shadow under the whole avatar, so it stands out from a busy game: `{"color": "#rrggbb", "x_px": 0, "y_px": 8, "blur_px": 12, "opacity": 0.5}`. The avatar's own shape, moved `x_px` right and `y_px` down (each −500 to 500 canvas pixels), its edge softened over `blur_px` (0 to 200), as dark as `opacity` (0 to 1); black by default. It falls from the outline too. Older readers draw none. |
| `aura` | none (not written) | A glow round the whole avatar that flickers softly, like an aura: `{"color": "#rrggbb", "size_px": 16, "flicker": 0.5}`. It reaches `size_px` (1 to 200 canvas pixels) from the avatar's edge; `flicker` (0 for a steady glow, up to 1) says how far it dims and shrinks as it breathes. White by default. Drawn after the outline and before the shadow. Older readers draw none. |
| `screen` | none (not written) | The avatar on an old screen: `{"background": "#101418", "lines": 0.4, "split_px": 2, "roll": 0.3}`. The whole canvas becomes a screen of `background` colour behind the pictures, with dark lines across it as dark as `lines` (0 to 1), a darker edge, red and green moved `split_px` (0 to 30 canvas pixels) right and left of blue, and a light band rolling down as bright as `roll` (0 to 1, 0 for none). With `"background": null` there is no screen round the avatar: the lines and the colours apart fall on the avatar's own shape, with no edge and no band. Older readers draw none. |
| `hatch` | none (not written) | Slanted lines across the avatar's own shape, as if drawn by hatching: `{"color": "#000000", "spacing_px": 12, "opacity": 0.5, "rising": false}`. Lines `spacing_px` apart (3 to 200 canvas pixels), as strong as `opacity` (0 to 1), falling to the right (`\`), or rising with `"rising": true` (`/`). Nothing is drawn round the shape. Older readers draw none. |

### `chroma_key`

Optional. Removes a solid background from every picture while drawing; the pictures in the file
stay untouched, so the setting can be changed or switched off at any time.

| Field | Default | Meaning |
|---|---|---|
| `color` | required | Background colour, `#rrggbb`. |
| `similarity` | `0.4` | Colours closer than this to the key disappear, 0–1. |
| `smoothness` | `0.08` | Width of the soft edge after `similarity`, 0–1. |
| `spill` | `0.1` | Width of the band after `similarity` where leftover background tint is greyed out, 0–1. |

How a pixel's distance `d` from the key is measured:

1. Turn both colours into BT.709 chroma: `Cb = (B − Y) / 1.8556`, `Cr = (R − Y) / 1.5748`,
   with `Y = 0.2126 R + 0.7152 G + 0.0722 B` and R, G, B in 0–1. Let `k` be the key's (Cb, Cr)
   and `s = |k|` its colour strength.
2. If `s < 0.05` (white, grey or black key): `d = 10 × |RGB − keyRGB| / √3`. Spill is not used.
3. Otherwise background in shadow counts as the key: `d` is the distance from the pixel's
   (Cb, Cr) to the ray that starts at `0.6 k` and runs outwards along `k`, divided by `s`.

Then, with `e = d − similarity`: alpha is multiplied by `smoothstep(e / smoothness)`
(`smoothstep(t) = t²(3 − 2t)` on t clamped to 0–1), and the colour is moved towards its own
brightness `Y` by `1 − clamp(e / spill, 0, 1)`. A zero `smoothness` or `spill` counts as 0.0001.
Reference implementations: `crates/fluxtuber-server/assets/chroma.js` and
`tools/chroma/reference.py`.

### `costumes`

Optional, at most 16. Other looks of the avatar that redeem effects put on by name
(`docs/effects/SPEC.md` §3.3, `costume` layer with `source.from = "avatar"`), so every friend
can wear their own drawn version of the same costume.

```json
"costumes": [
  { "name": "frog", "label": "Жабка",
    "frames": { "idle": "images/frog.png", "talk": "images/frog-talk.png" } },
  { "name": "crown", "parts": { "hat": "images/crown.png" } }
]
```

| Field | Meaning |
|---|---|
| `name` | What effects call it: 1–32 of `a-z`, `0-9`, `-`, `_`; unique in the file. |
| `label` | Optional name shown in the program, 1–60 characters. |
| `frames` | Whole pictures that replace the avatar while the costume is on: `idle` required; `talk`, `blink`, `talk_blink` optional and fall back to `idle`/`talk` like avatar frames. Required for `frames` avatars. |
| `parts` | Rigs only: part id → picture that replaces that part's picture; other parts stay. A rig costume needs `frames` or `parts`. |

Every picture they name must be in `images/`, like the avatar's own.

### `expressions` and `toggles`

Optional. Moods and extras the streamer switches by hand, by a key or by a reward. The keys and
rewards themselves live in the streamer's settings, never in the file, so a friend's avatar
stays safe to share.

```json
"expressions": [
  { "name": "sad", "label": "Сум", "parts": { "smile": "images/frown.png" }, "show": ["tears"] },
  { "name": "sleepy", "hide": ["eyes-open"] }
],
"toggles": [
  { "name": "glasses", "label": "Окуляри", "parts": ["glasses"], "on": true },
  { "name": "cap", "parts": ["cap"], "group": "hats" },
  { "name": "crown", "parts": ["crown"], "group": "hats" }
]
```

An **expression** is a mood of the whole avatar. At most one is on; none means the avatar as
drawn. At most 32.

| Field | Meaning |
|---|---|
| `name` | 1–32 of `a-z`, `0-9`, `-`, `_`; unique among expressions. |
| `label` | Optional name shown in the program, 1–60 characters. |
| `frames` | Frames avatars: the mood's pictures, like costume frames (`idle` required). Required for them. |
| `parts` | Rigs: part id → picture drawn instead of the part's own. |
| `show` | Rigs: parts that appear only while a mood that lists them is on. |
| `hide` | Rigs: parts hidden while this mood is on. A part may not be in both lists. |
| `moves` | Rigs: part id → `{ "dx", "dy", "turn_deg" }`, added to the part's own `x`, `y` (in the space they are given in, up to 20000 pixels either way) and `rotation_deg` (up to 360 either way) while this mood is on: an arm raised, a head tilted. Its children move with it. Each number defaults to 0; older readers ignore the field. |
| `light` | Rigs: the light while this mood is on, in place of `effects.light`, written the same way. |
| `light_off` | Rigs: `true` turns the light off while this mood is on; not with `light`. Not written when off. |

A rig expression needs at least one of `frames`, `parts`, `show`, `hide`, `moves`, `light`, `light_off`.

A **toggle** is an extra a rig wears on its own, independent of the mood. At most 32; rigs only.

| Field | Meaning |
|---|---|
| `name` | As for expressions; unique among toggles. |
| `label` | Optional name shown in the program. |
| `parts` | 1–128 part ids that show only while the toggle is on. |
| `on` | `true` when the toggle starts on. Default `false`. |
| `group` | Optional, same characters as a name. Toggles of one group take turns: switching one on switches the others off. At most one per group may start on. |

A toggle that is on shows its parts even if an off toggle lists them too; only the mood's own
`hide` wins over it. A costume that is on still replaces pictures on top of all this. The rules
are in `crates/fluxtuber-format/src/expression.rs` (`shown`, `flip`).

### `anchors`

Optional. Where effects aim, in canvas pixels. Every field is optional; the overlay guesses a
missing one from the part of the canvas that has pixels.

```json
"anchors": { "head": { "x": 540, "y": 210 }, "face": { "x": 540, "y": 330 },
             "body": { "x": 540, "y": 650 }, "feet": { "x": 540, "y": 1040 },
             "hit_box": { "x": 260, "y": 120, "w": 560, "h": 940 } }
```

Points must lie on the canvas; `hit_box` must have a positive size and fit on the canvas.
Throws aim at a point and miss outside the hit box.

## Effect files

Effects that play on an avatar when a viewer redeems a reward have their own file,
`.fluxtuber-effect`: a zip with `effect.json` and its pictures and sounds. It is described in
[effects/SPEC.md](effects/SPEC.md) §3. An avatar only names its costumes and aim points for those
effects (the `costumes` and `anchors` fields above).

## Planned for later versions

Fuller physics. They will be added as optional fields
while old readers can still draw the avatar, or as version 2 if not.
