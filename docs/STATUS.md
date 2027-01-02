# Status

Where FluxTuber 0.0.1 stands: what is tested, what is not, and what comes next. The plan for
the full PNGTuber program is in [PLAN-PNGTUBER.md](PLAN-PNGTUBER.md), the effect files in
[effects/SPEC.md](effects/SPEC.md).

## Tested

- `sh scripts/check.sh` runs on every change: formatting, clippy with no warnings, all tests,
  byte-reproducible fixtures from independent Python encoders, JavaScript checks in Node, a
  release build, and the drawing check of the settings window under Xvfb
  (`scripts/window-check.sh`: every page is compared with a full repaint, light and dark).
- Avatar files (`.fluxtuber`), Remix, PNGTuber Plus and RahiTuber import, chroma key, the avatar editors, the
  rewards rules and the overlay logic have unit and integration tests.
- Damaged and cut-off files (since 2026-12-29): every import test file (PNGTuber Plus, Remix,
  RahiTuber, `.fluxtuber`) and made-up Krita, OpenRaster and PSD drawings are cut short and have
  bytes changed at random, also inside their zip files; each import must end with an avatar or
  an error. The same goes for avatar, effect and backup files as FluxTuber reads them, and for
  the picture headers it reads an effect's weight from. `check.sh` runs 60 copies of each;
  once, 20 000 to 60 000 copies of each were run with `FT_DAMAGED_ROUNDS` (3000 also in a debug
  build, which stops at any number that runs over), and none crashed.
- Import tried on real files on 2026-12-26: the twelve demo avatars in the PNGTuber Remix
  repository (seven of today's format, five older ones that keep pictures inside the sprites,
  which needed a fix that day) and real PNGTuber Plus avatars from about 1000 px up to a 4K
  canvas (2.1 s and about 50 MB for the 4K one with a release build). Each opened and was looked
  at in the overlay in Chromium; none is shipped. Since 2026-12-27 the demo models' tails come in
  as parts that bend and wag, fastened at their root, and were looked at that way in Chromium. The RahiTuber repository has no sample avatar,
  so RahiTuber import is tried only on the test files made for FluxTuber.
- PNGTuber Plus import, checked again on 2026-12-30 against Plus's own source: every field of
  a sprite comes along now, also keys that show and hide sprites (as toggles; the key is set
  again on the Control deck page) and the limits on how far a sprite turns. Real saves tried that
  day (not shipped) need a few dozen times fewer pixels once the empty edges are cut, and the
  files come out about a third smaller than the saves. Plus's separate
  settings file brings the blink, the jump and the jump on a costume change: the window finds it
  beside the save or in Plus's own data folder, or it can be packed in one zip with the save. Its
  costume keys are not read; "Digits 1–0 for expressions" on the Control deck gives the looks
  Plus's default keys. Not tried with a real Plus settings file, only with files made from
  Plus's source. How to bring an avatar
  over: [guide](guide/bring-avatar.md).
- PNGTuber Remix import, checked the same day against Remix's own source and its demo models:
  the turn limits, `ignore_bounce` (the bounce leaves a sprite's trailing alone) and following
  the mouse the other way (`pos_invert_x`, `pos_invert_y`) and the delay with which a sprite
  follows (`mouse_delay`, as `look.follow_ms`) come along now. Since 2027-01-01 the rotating sway (`rot_frq`, `rot_degree`, held inside the turn limits) comes along as a part that rocks (`rock`), though no demo model uses it. Since
  2026-12-31 the wiggle shader comes along as a part that leans (`twist`, drawn on a canvas in
  rows that turn round one point; checked in node and headless Chromium 124 on a made-up avatar,
  as no Remix demo model uses it); the window's preview shows such parts still.
  The light (`settings_dict.light_states`, one per state) and the sprites' normal maps
  (`normal_id`) come along as `effects.light`, expressions' `light` and parts' `normal_map`,
  drawn in OBS on each part's canvas and worked out as Godot lights a 2D picture, as far as its
  documentation goes. Checked in node and headless Chromium 124 on a made-up avatar and by eye on
  Remix's normal-map demo, but never next to Remix itself, as Godot can't run here. The window's
  preview draws the light too (since 2027-01-01), with the same sums, except on parts that bend
  or are clipped to their parent. A mirrored part is lit on the side that faces the light once
  mirrored (before 2027-01-01 the overlay lit the other side).
  Remix's whole-model outline (`model_effects.effect_type` 1) comes along as `effects.outline`;
  its aura, CRT screen, hatches and "hyper" effects do not.
- RahiTuber import, checked on 2026-12-30 against RahiTuber's own reading and writing of its
  layer files: layers that keep turning and the blend modes Add and Multiply come along now;
  Lighten, Darken, Subtract, Erase and clipping by blend mode are drawn normally, with a note.
  Since 2026-12-31 the bounce also moves sideways, turns and grows as the first bouncing layer
  says (`bounceMoveX`, `bounceRotation`, `bounceScaleX/Y`), for the whole avatar, in OBS; the
  window's preview shows only the jump up and down. Layers that follow the mouse or a gamepad's
  left stick (`trackingEnabled`, `trackingType`, the layer's or the file's `GlobalTracking`
  limits, `trackingSmooth`, also turning as it goes down with `trackingRotLimitY` and a round
  path with `followElliptical`, and growing with `trackingScaleHorizontal/Vertical`, each pair
  averaged as FluxTuber grows a part evenly, the split and bottom-left scale modes read as the
  simple one) come along as a part's look; the right stick and the cross buttons are left out. Layers that do not bounce stay put while the others jump
  (`ignore_bounce`); bouncing layers all jump as the first of them does. A layer that moves with
  another one hides with it as in RahiTuber (`hideWithParent`, on unless set), and takes its
  colour with `inheritTint` (a fixed colour: the other layer's matching picture's tint). A layer
  clipped to another layer or folder (`clipID`, also inside out with `clipInvert`) comes along as
  `clip_to` and `clip_invert`, clipped to one picture at a time (checked in headless Chromium 124
  with tools/browser/clip_check.js on a made-up avatar). Stretching with motion
  (`motionStretch`, `stretchStrengthX/Y`) becomes the trailing part's stretch, along its longer
  side only. Mouths for sounds take the talking picture's tint unless `separatePhonemeTints` is on.
- PNGTuber Remix appendages whose end is fixed to another sprite (`anchor_id`) come along tied
  to that part (`bend.end_at`, 2026-12-31), in OBS; the window's preview draws them free. Checked
  only on a made-up file and in node, not on a real Remix avatar or in a browser.
- The overlay, the control page and the web editor were driven in headless Chromium 124
  (`tools/browser/pages_check.js`, `tools/editor/browser_check.js`), last on 2026-12-21.
  `tools/browser/moods_check.js` switches every expression and toggle through the local API
  and checks the overlay's pictures; `tools/browser/effects_check.js` plays every effect and
  checks, every 100 ms, that it shows and leaves nothing behind. A costume worn together with
  an expression, also across a reload of the overlay, was checked by hand the same day.
  `tools/browser/chroma_check.js` removes a green background with the control page's panel
  and checks the preview and the overlay pixel by pixel; `tools/browser/gif_check.js` checks
  `gif=restart` and `gif=once` with GIFs that turn from red to blue; `tools/browser/blend_check.js`
  checks part opacity and blend modes by the colour of the pixels. On 2026-12-23
  `tools/browser/sheet_check.js` (sprite sheets), `rainbow_check.js` (rainbow parts) and
  `rahituber_check.js` (a RahiTuber set with states, a tint, a sprite sheet and breathing,
  imported and switched through the local API) were added and passed; `bounce_check.js` now
  also checks the squash on blinking, and `drag_check.js` a part that trails behind a jump; `moods_check.js` also steps round the
  expressions and a group of toggles with one button, and `clip_check.js` checks a part clipped
  to its parent, also turned. The same day every browser check above passed again. On
  2026-12-24 `drag_check.js` gained a springy part, `vowel_check.js` checks mouths drawn for
  vowels, and `vowel_mic_check.js` plays a made-up voice as Chromium's microphone and checks that
  the microphone page hears "a", "i" and "o" in turn (Chromium started with a fake microphone
  playing a WAV file the check writes); `mic_check.js` passed with that microphone too. On
  2026-12-25 `hit_check.js` (parts knocked back by a thrown effect) and `bend_check.js` (a tail
  at rest and wagging) were added and passed, and `mic_check.js` now also checks the
  microphone hotkeys and push-to-talk. The same day `guest_check.js` (the guest page of the
  public door, from signing in through a stand-in Fluxer to a sent avatar the host shows) and
  `guest_mic_check.js` (the guest's microphone with a made-up voice, every frame the page
  sends) were added and passed. `sheet_check.js` now also checks a mouth sheet that starts over.
  On 2026-12-28 `voice_vowels_check.js` was added and passed: one page publishes a made-up
  voice to a LiveKit server in development mode built from its source, and the overlay page
  hears "a" and "i" in it, and since 2026-12-29 its loudness too. On 2026-12-29
  `fluxer_voice_check.js` was added and passed: it goes the whole way, with a pretend Fluxer
  (`fake_fluxer_voice.py`) whose voice grant points at that LiveKit server. FluxTuber's bot
  joins the followed person's channel, the overlay opened with `?voice=` listens, and the event
  stream says when the person speaks, both vowels, their loudness and that they stop on leaving.
  Its first run found two faults that the other checks had missed (no vowel or loudness ever
  left the overlay, and a person who left while speaking kept talking); both are fixed.
- What each kind of movement costs the overlay (`tools/browser/overlay_cost.js`, 2026-12-25):
  three people with a 512 × 512 avatar, each with one moving part, in headless Chromium 124 in a
  container with 4 cores and no GPU, at 1920 × 1080. Share of the page's main thread: still or
  clipped 0.02 %, talking with a jump 2.0 %, a sprite sheet at 8 frames a second 1.9 %,
  swaying, spinning, breathing or a rainbow 3.5 to 4.0 %, a part that trails behind while
  talking 5.9 %, a wagging tail that bends 11 % (17 % before it was drawn at 30 frames a
  second like the sways). Added 2026-12-31: a leaning part 11 %, a light while talking 2.5 %
  (the lit pictures are worked out again only after a part moves well away), an outline or a
  shadow under the avatar while talking 1.5 to 1.7 % (the avatar is drawn on a layer of its own
  then, so the jump moves the layer and the filter is not worked out again; 17 % and 7.7 %
  without that). A browser with a GPU, as in OBS, should need less; not
  measured.
- The room for friends: invites, sign-in with Fluxer (PKCE, one-time state, a refused bot, the
  token revoked) and the host's buttons are tested against a stand-in Fluxer API
  (`crates/fluxtuber-server/tests/room.rs`), and the «Кімната» page was clicked through on X11.

## Not checked yet

To check much of this on a real computer in one go, run `bash scripts/pc-test.sh` in the project
folder. It builds FluxTuber there, starts it with a temporary data folder on another port (your own
settings and avatars stay as they are), and checks the pages, the microphone, the window, 10
minutes under the load of 5 overlays, a restart and a crash. Everything goes into
`pc-test-result.txt` beside it, with user and computer names and addresses taken out; git ignores
that file. It can also ask you to open the overlay in OBS or a browser and say what you saw.

Its first run on a real Linux computer (2027-01-02, a Wayland session with PipeWire) passed
every step: the build, the pages, the microphone inside the program with a real microphone and a
real voice, the window, 10 minutes with 5 overlays, a restart and a crash, with no warnings in either
log. It also showed three things that are fixed since: the microphone list had 20 entries, most of
them ALSA plugins and the same card several times (now only PipeWire, PulseAudio and each card's
input); the window read everything from the server again on every «talks / stops talking» (now
at most every 3 seconds for such events, which took its processor use from about 4 % to about 1 %
while someone talks); and the result file hid a package version as if it were an address.

- **A real voice.** Vowels were heard only from made-up voices (a buzz through textbook
  formants). A real microphone and a real voice were tried once, for loudness and talking only
  (the test script above), not for vowels.
- **Real services.** Twitch and SyrnykCast redeems were tested only against imitations of both
  services, and Twitch chat commands (`!hat`) only against messages shaped as Twitch documents
  them. Sign-in with Fluxer was tested only against a stand-in API built from Fluxer's
  documentation, and the public door never behind a real Caddy. Fluxer voice was tested only
  against a pretend instance whose voice grant points at a LiveKit server in development mode
  built from LiveKit's source; a real Fluxer voice room was never joined. A community's member list
  was read only from a pretend instance built from Fluxer's source.
- **Desktop portals.** The pult's combinations through the GlobalShortcuts portal on Wayland
  were tried against a pretend portal on a private session bus, and the window's «no portal»
  path on a bus without one; never with KDE Plasma, GNOME or Hyprland.
- **Gamepads and MIDI controllers.** The pult heard buttons and notes from made-up device files
  (a pipe in `/dev/input` and one in `/dev/snd`) and played the effects; never a real gamepad or
  MIDI controller.
- **Real OBS** and Firefox.
- **The ways in for friends.** The Caddy, WireGuard, SSH tunnel and Cloudflare Tunnel setups in
  the guides follow the tools' own documentation but were never run on a real VPS or domain
  (on 2027-01-02 Caddy 2.6.2 found the room guide's Caddyfile valid, and with `localhost` and
  its own certificate it passed HTTPS on to the public door on one machine);
  the new tunnel services were checked for syntax only.
- **RahiTuber import** on a real RahiTuber save (only own test files so far). PNGTuber Plus
  import was run on real saves, which had no nested sprites; nested ones only on own test files.
- **Packages.** The PKGBUILD was built with `makepkg` on 2027-01-02, but not on Artix or Arch:
  pacman 6.0.2's makepkg on Ubuntu, without its dependency check and `check()`, made both
  packages, with the files, dependencies and services they should have, and the packaged
  server started and answered; it links only what its `depends` name. Installing them with
  pacman and the services under dinit are still to try. `scripts/check-packaging.sh` runs
  its steps for both packages (it had stopped working when the settings window got a package
  of its own; fixed 2027-01-01). Every package name it uses was found on packages.artixlinux.org on 2027-01-01: gcc-libs,
  glibc, ca-certificates, alsa-lib, libxkbcommon, libxkbcommon-x11, wayland,
  hicolor-icon-theme, libx11, libxcb, libxcursor, libxi, zenity, kdialog, and rust, which
  provides cargo; pipewire-alsa and pulseaudio-alsa (both in world) on 2027-01-02. The dinit and OpenRC services are checked for syntax
  only, and the systemd units for their sections (the one for FluxTuber itself with systemd-analyze). The container image was built and run again on 2026-12-27, with the camera in (it had
  stopped building when the built-in effects were added, as their files were not copied in); a
  camera passed into a container was not tried.
- **Wayland compositors.** The settings window runs on X11 and Wayland alike (see below). It
  was run on X11 (Xvfb) and on Wayland under weston without a screen; not yet on a
  Smithay-based compositor or with a real mouse on Wayland.

## Windows

The server and the settings window build for Windows (x86_64, MinGW) since 2027-01-01, and
`scripts/check.sh` keeps them building when that target is installed. On 2027-01-02 they ran
in Wine 9.0 on Linux, not yet on a real Windows: the server answered, took a PNGTuber Plus and
a Remix avatar, and its overlay and control page passed six of the browser checks (rocking,
bending, one part moved by an effect, outline, sprite sheets, the pages); the window drew its
pages in Ukrainian, started the server by itself when none answered, and «Додати себе» worked.
Wine has no real PowerShell, so the file windows were not tried. On Windows the pult's combinations are registered with the system since 2027-01-02, so they
should work while a game is in front too (in Wine a combination reached its tile with the
window in front; Wine itself passes them no further), and
gamepads, MIDI controllers, the camera and the mouse-following are not there yet; the file
choosers are Windows' own, shown through PowerShell, and web addresses open through Windows' own handler (both written and built, not tried on Windows) ([PLAN-PNGTUBER.md](PLAN-PNGTUBER.md), Stage I). `scripts/package-windows.sh` builds a zip
of both programs from Linux, each with FluxTuber's icon for Explorer; none has been published.

## X11 and Wayland

The settings window (`fluxtuber-studio`) runs natively on both X11 and Wayland, Smithay-based
Wayland compositors included:

- It draws on the CPU (tiny-skia through softbuffer), so it needs no GPU driver and never
  competes with the game or OBS for the GPU.
- The window's app id is `io.github.yellowhearth1.FluxTuber`, the same as the desktop file, so
  Wayland compositors show the right name and icon. On X11 the same id is the window class
  (matching `StartupWMClass`), and the window sets its own icon too, because many X11 window
  managers and task bars show only that.
- An idle window uses no CPU on either; the live preview of «Розставити частини» redraws only
  as often as its picture can change.
- File dialogs come from `zenity` or `kdialog`, which work on Wayland. Without either, a path
  field is shown instead.
- Dropping files onto the window is not available on Wayland (the windowing library does not
  support it there yet), so on Wayland the editor offers its "choose" buttons and the path field
  instead of a drop hint.
- Pictures drawn larger than their own size in the settings window (a zoomed-in preview, or a
  small pixel-art canvas) can sit up to one picture pixel off the checkerboard behind them; the
  drawing library rounds their position to whole picture pixels. The overlay in OBS is exact.
- The overlay is a browser source inside OBS, so it does not depend on the desktop at all: its
  background is see-through on X11 and Wayland alike, with no chroma key needed.

## Next

The stages of [PLAN-PNGTUBER.md](PLAN-PNGTUBER.md), in order:

- **The streamer's own microphone:** the browser page at `/mic` is in (loudness, screaming,
  mute with M, works behind another tab), and so is the microphone inside the program (ALSA,
  the «Мікрофон» page, vowels, with the streamer's own stored the same way as on the page), which was tried only with an ALSA test
  device that plays a file. Both have «Виміряти тишу» since 2026-12-29: tried in the program
  with an ALSA device fed room noise in real time through a pipe, and on the page with a
  Chromium whose fake microphone played room noise. With PipeWire 1.0.5 and pipewire-alsa but
  no session manager (2027-01-02), the program saw PipeWire's ALSA devices, but the default one
  never opened: FluxTuber then waited for ever, at start too. Now it gives up after 5 seconds and
  says so on the «Мікрофон» page, and starting no longer waits for the microphone.
- **Expressions:** expressions, toggles, rewards that switch them, Remix states, PNGTuber Plus
  costumes and control by HTTP from hotkeys or a Stream Deck ([guide](guide/control.md)) are
  in, and RahiTuber states come along as toggles and expressions. A rule can also play by itself
  on a timer, every so many seconds give or take a few. The studio's «Пульт» page has a tile for
  each of these with a key combination the streamer sets; the combinations work while the
  FluxTuber window is in front, and on X11 those with Ctrl, Alt, Super, F1 to F24 or the number
  pad also while another window is in front; tried on X11 (Xvfb) on 2026-12-26, push-to-talk
  included. On Wayland a desktop with the GlobalShortcuts portal (KDE Plasma, GNOME 48 and
  newer, Hyprland) can take the combinations when the streamer ticks it; elsewhere each tile
  copies its own command («Команда») for the compositor's hotkeys.
- **Camera:** OpenSeeFace's tracking over UDP moves one person's avatar: it blinks, opens its
  mouth if chosen, leans and tilts with the head, counted from «Сиджу прямо» (2026-12-26). It was
  tried with tracker packets made by a script and in Chromium, not with OpenSeeFace and a real
  camera. FluxTuber can also watch the face itself (2026-12-27): it runs OpenSeeFace's models in
  Rust on pictures from a V4L2 camera, the OBS Virtual Camera too, after downloading them with
  one press. Parts with a `look` can follow the eyes then, with OpenSeeFace's gaze model, and since
  2026-12-28 with OpenSeeFace beside FluxTuber too, from the pupils it sends. The
  models were checked on a real photo of a face against onnxruntime (the same numbers), the
  pupils were found where they are on real photos, and the download from GitHub and the settings
  window were tried on Xvfb, but not yet with a real camera; the head angles from the points are
  rough and how far the pupils move for a full look is a first guess. Parts with a `look` (from
  PNGTuber Remix avatars that follow the mouse, the tracker or a gamepad's left stick) follow the
  head, the eyes, the mouse pointer or W A S D and the arrows on X11, or a gamepad's left stick
  on X11 and Wayland alike
  (tried with a made-up device file, not a real gamepad); the Remix demo that follows the mouse was tried that way in Chromium on Xvfb.
- **Animation:** jumps, screaming, sway, hop, spin, rocking like a pendulum (since 2027-01-01, in OBS and the live preview), breathing, blend modes, pixel art and parts
  that stay put are in, and an effect can fade the avatar or one part. Parts can also be
  tinted or go round the rainbow, and sprite sheets play, from the start each time a part appears if wanted (PNGTuber Remix, PNGTuber Plus and RahiTuber sheets come along).
  Parts trail behind, stretch, turn and spring, and mouths can be drawn for the vowels a, i, u,
  e, o, which the microphone page hears, and the overlay hears in Fluxer voice, with each speaker's
  loudness, where the channel is not end-to-end encrypted (tried with a LiveKit server of our own and a made-up voice, also
  the whole way with a pretend Fluxer whose bot joins it, not with a real Fluxer instance). Parts can be knocked back when a thrown effect hits, and tails, hair and
  ropes bend, sag and wag in OBS (the window shows the curl, sag and wag too). Since 2026-12-31 parts
  can lean back and forth from the bottom up and be lit by a light through their normal maps
  (the window's live preview shows the lean and the light too), and the whole avatar can have an outline,
  which the window draws too, and a soft shadow under it; since 2027-01-01 also a
flickering glow round it (an aura; the window draws the shadow and the aura too, the aura
without its flicker), which PNGTuber Remix's aura becomes, and an old
screen it can sit on (lines, colours apart and a rolling band, in OBS only), which Remix's CRT
screen becomes, and hatching across it, which Remix's hatches become. The placing page can show the avatar as people with no red, green or blue cones, or
  with no colour at all, would see it. Since 2027-01-01 the live preview can also talk with the voice from the
  microphone in the program (tried with an ALSA test device fed a tone in real time, on
  Xvfb: the mouth opens and the avatar jumps about half a second to a second behind the voice
  in a debug build).
- Viewers on everyone's avatar (an effect can already move one part, and a rule can limit each
  viewer), rooms with guests' own microphones, physics, a full editor.

## Room for friends

Friends can come in by an invite link and sign in with Fluxer, through a public door behind the
host's Caddy ([guide](guide/room.md)); the host lets them in, sends them out or keeps them out
on the «Кімната» page. Guests send their own avatars from their page, and the host looks at every
picture before it shows (or lets them show at once). Guides cover a home port, a VPS with WireGuard or an SSH tunnel,
and Cloudflare Tunnel ([other ways](guide/room-ways.md)). Guests can also talk through their
own microphone on their page: it measures loudness on their device and sends only talking and
a loudness step. Each person on the list can say whether their avatar follows their own
microphone, Fluxer voice, either one, or (by default) their own microphone while it is
connected. The start page has steps for streaming with friends in the room. A friend who has FluxTuber
too can join from the program instead of the browser: it pairs through the browser once (a
code to compare), then sends their talking from the microphone in the program, and the host can
disconnect it on its own. Two FluxTubers can link for a collab: one host makes a collab link,
the other pastes it and compares the room's fingerprint, both say yes, and either can break the
link. Each host ticks which of their people show in the other room, and those people, their
avatars and their talking cross the link. Viewer effects on those people play on the other
stream too when its host ticks that for the link (off by default, at most one every 2 s). Since 2026-12-26 a collab also works
with no domain: a link by key (`ftj1.`) and a connection by key (iroh), straight between the
computers or through a relay (n0's by default, the host's own, or none); checked between two
servers on one machine only. Still missing: friends' FluxTuber apps as guests over the
connection by key (meanwhile a friend who has FluxTuber links their own room by key instead,
which brings their avatar and talking the same way), and other per-stream choices for people from a linked
room beyond keeping one off the stream and (since 2027-01-01) showing them with one of the
host's own avatars. An own relay runs as the stock `iroh-relay` program with the settings file
and the dinit, OpenRC or systemd service in `packaging` ([guide](guide/room-ways.md#4-your-own-relay-for-collabs-by-key));
the systemd units for it and for the tunnels are checked only for their shape.

## Still missing for shared overlays

- Friends keep their own avatars: a friend uploads once and every streamer who has them sees
  the update. A friend with FluxTuber already does, as a guest in the room (their page sends
  their avatar) or through a collab by key (their own room sends theirs, with every change);
  only a friend without FluxTuber still needs the streamer to keep their avatar.
- Per-stream overrides of a friend's effects. A friend from a linked room can already be shown
  with one of the streamer's own avatars, on that stream only.

Already done: only people in voice are shown, muted people are marked and can have their own
pictures, people who are not on the list show their Fluxer profile picture, and the link can
place the row, name everyone, cross-fade pictures and leave people out (`hide=`). A person can
keep several avatars and switch between them in turn, by a reward rule, a button in the program
or the local API (`POST /api/people/{id}/avatar/next`).
