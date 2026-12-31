# Assembly editor in the studio: plan

## Коротко українською

FluxTuber не малює модельку з нуля. Митець малює частини в Krita (чи деінде), а FluxTuber
допомагає їх скласти: підказує, куди й як вставляти частини, які рухи й ефекти можна на них
накласти, і дає ці ефекти редагувати. Мета: як у RahiTuber і PNGTuber Remix за можливостями,
але так просто, щоб будь-який митець вставив 2, 4, 6, 10, 20 чи скільки завгодно частин і
одразу мав готового PNG-тюбера. З PhotoCraft (ArtCraft) беремо лише рівень охайності й
зручності інтерфейсу, а не інструменти малювання.

## 1. The artist's path this editor serves

1. Draw the parts in Krita, GIMP, Photoshop or any program, on one canvas, one part per layer.
2. Bring them in: the whole layered file (Krita `.kra`, OpenRaster `.ora`, PSD) or a handful of
   PNGs dropped at once.
3. FluxTuber puts every layer where it was drawn, guesses its role from its name (mouth open,
   mouth closed, eyes, hair, tail, body…), and shows what it guessed in plain words.
4. The artist fixes what it got wrong by clicking parts on a canvas, sets pivots by dragging,
   picks movements and effects from lists, watches the live preview talk and blink, saves.

## 2. What RahiTuber and PNGTuber Remix offer that matters here

From PLAN-PNGTUBER.md §2: parts on a tree with pivots; z order; talk and blink roles; per-part
movement (wobble, bounce, rotation follow, squish), physics and appendages for hair and tails;
states and costumes switched by keys; mouth shapes; scream pictures; sprite sheets. FluxTuber's
format covers parts, pivots, roles, wobble, bounce, blink and now costumes and hit points;
the rest is in PLAN-PNGTUBER stages B, C and F.

## 3. What PhotoCraft (ArtCraft) shows about polish (checked 2026-12-19)

PhotoCraft (github.com/storytold/photocraft, MIT or Apache-2.0, egui on wgpu, early alpha) is a
full image editor; its drawing tools are out of scope here. What carries over is how it feels:
a real canvas with zoom and pan, a layer panel with drag to reorder, groups, show and lock
toggles, handles to move, rotate and scale, a history list, opening layered PSD, Krita and
OpenRaster files with names and positions kept. No PhotoCraft code is copied; only the list of
features was compared.

## 4. Stages

### A1. Canvas and placement (iced `canvas` feature, part of iced, no new crate)

Status: «Розставити частини» on the Avatars page is in (`crates/fluxtuber-studio/src/arrange.rs`,
`src/app/arrange.rs`, `src/pages/arrange.rs`). A click picks the topmost drawn pixel of a shown
part; tools move, turn and size the chosen part or move its pivot without moving the picture;
the layer list picks parts and moves them up or down; state buttons show the avatar talking,
blinking or muted; sliders, undo and redo work; saving replaces the avatar file under the same
id. Later added: zoom (buttons, Ctrl and the wheel) and moving the view (right or middle
button), when the chosen part shows and whether it sways, plain checks under the canvas (no
moving mouth, no blink, a part off the canvas, an unreadable picture, a part that spins, breathes
or squashes about a pivot outside its picture; swaying only moves a part, so it does not count) and a live preview that talks, blinks and jumps like the overlay. Still
to do: nothing from this list. Dragging a layer onto another one in the list, renaming a part and nudging it with the arrow keys came next.

- Canvas view with zoom, pan and a checkerboard, the avatar drawn in its pose.
- Click a part to select it; drag to move, handles to rotate and scale, drag the pivot.
- «Куди влучати»: drag the head, face, body and feet points and the hit box.
- Layer panel: drag to reorder, show/hide while editing, rename, roles as plain checkboxes.
- Undo and redo for every change, Ctrl+Z / Ctrl+Shift+Z by physical key.
- The effect editor's timeline gets draggable bars on the same widget.

### A2. Bringing parts in

Status: `.ora` import is in (`crates/fluxtuber-import/src/ora.rs`). Hidden layers are left out
with a warning for now, because a part cannot be hidden in the avatar file yet. Layer opacity
and the blend modes multiply, screen, add and overlay are kept (part `opacity` and `blend`);
other modes and group opacity are reported as not brought over. Krita `.kra` files are read directly as well (`src/kra.rs`: layer list, LZF tiles, layers trimmed to
what is drawn), checked on a file saved by Krita 5.2. The import report lists the roles guessed from layer names, the swaying parts and what is missing (`src/report.rs`), in the studio and on the web page. Layered PSD files (8-bit RGB, raw or PackBits channels, folders) are read too (`src/psd.rs`), checked on a file saved by Krita 5.2.

- Open Krita `.kra` and OpenRaster `.ora` (zip + PNG + XML; read with the zip reader we have):
  every layer becomes a part at its drawn place, groups become parents, hidden layers come in
  hidden, names kept.
- Open PSD the same way (needs a reader crate, chosen with a licence and supply-chain check;
  candidate `psd`, MIT).
- Drop many PNGs at once: same-sized pictures stack on one canvas; roles guessed from file
  names in Ukrainian and English (the web editor's guesses move into Rust and are shared).
- Trim empty edges of each part on import, so files stay small and pivots land on the drawing.
- A clear report after import: «18 частин: 2 роти, 2 пари очей, волосся (гойдатиметься), …».

### A3. Guidance

Status: the guide now follows the layered path (draw in Krita, save, open the file) and offers
an empty `.ora` template with one named layer per part (`GET /api/drawing-template`, made by
`fluxtuber-import/src/ora/template.rs`); Krita opens it with the names kept. The checks in plain
words are in the editor (A1), and so are hints for each role: what it does and which movements
suit it.

- A first-time path in «Просто»: «Намалюй у Krita так: одне полотно, кожна частина на своєму
  шарі, назви шарів такі…», with a picture and a ready Krita template file.
- Per-part hints: what each role does, which movements suit hair, ears, tails, accessories.
- Checks in plain words: a talking avatar with no open mouth, blink pictures that do not line
  up, parts far outside the canvas, very large pictures, a pivot outside its part.

### A4. Movements and effects on parts

Status: sway is set per part (how far across, how far up and down, how fast) and the live
preview shows it moving as the overlay does. A part can be mirrored left to right or upside
down; the canvas draws mirrored copies of its pixels, since it cannot mirror while drawing.
A part can also hop when speech starts, squashing a little at the top (`hop` in the avatar
file; the overlay and the live preview draw it alike). It can also keep turning (`spin`, like
a fan or a halo) or breathe (`breathe`, growing and shrinking a little), with its children
following. Later added: trailing behind with stretch, turn and spring (`drag`), knocked back
by hits (`hit`), and bending along its length like a tail (`bend`; the window draws its
curl, sag and wag, OBS also its swing as the avatar moves).

- Movements as a list per part: sway, bounce on talk, squish, follow, with sliders and a live
  preview; physics and appendages (PLAN-PNGTUBER Stage F) in the same panel under «Додатково».
- Costumes and expressions: show the avatar in each costume, swap part pictures by clicking a
  part and choosing a file; preview with the effect that puts it on. Done 2026-12-28: with an
  expression shown on the board, moving or turning a part changes it in that expression only
  (`moves`).
- Effects on the avatar (throws, sprites, texts, costumes) previewed on this canvas, aiming at
  the points from A1.

### A5. Talk, blink and scream preview

Status: done. The state buttons show the avatar talking, screaming, blinking or muted, the live
preview talks, blinks, jumps and screams on its own, and since 2027-01-01 it can follow the
voice from the microphone in the program instead.

- A simulator bar: «мовчу / говорю / кричу / моргнув» and the microphone, as in PLAN-PNGTUBER
  Stage G, so the artist sees every state before saving.

### Not planned

Painting, selections, filters, colour management and the other drawing-program tools. Parts are
drawn elsewhere; FluxTuber puts them together.

## 5. Dependencies

- iced `canvas` feature: part of iced 0.14; draws through tiny-skia on the CPU like the rest of
  the window, so Wayland and GPU-free use stay as they are.
- PSD reader: chosen at A2, named in that stage's report.
