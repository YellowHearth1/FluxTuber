# Status

Where FluxTuber 0.0.1 stands: what is tested, what is not, and what comes next. The plan for
the full PNGTuber program is in [PLAN-PNGTUBER.md](PLAN-PNGTUBER.md), the effect files in
[effects/SPEC.md](effects/SPEC.md).

## Tested

- `sh scripts/check.sh` runs on every change: formatting, clippy with no warnings, all tests,
  byte-reproducible fixtures from independent Python encoders, JavaScript checks in Node, a
  release build, and the drawing check of the settings window under Xvfb
  (`scripts/window-check.sh`: every page is compared with a full repaint, light and dark).
- Avatar files (`.fluxtuber`), Remix and RahiTuber import, chroma key, the avatar editors, the
  rewards rules and the overlay logic have unit and integration tests.
- The overlay, the control page and the web editor were driven in headless Chromium once
  (`tools/browser/pages_check.js`, `tools/editor/browser_check.js`).

## Not checked yet

- **Real services.** Twitch and SyrnykCast redeems were tested only against imitations of both
  services. Fluxer voice was tested only against a pretend instance; a real LiveKit room was never
  joined.
- **Real OBS** and Firefox; effects frame by frame in a browser.
- **RahiTuber import** on a real RahiTuber save (only own test files so far).
- **Packages.** The PKGBUILD was never built with `makepkg`, and its package names were not
  checked against the Artix repositories. The dinit and OpenRC services are checked for syntax
  only. The container image was built and run.
- **Wayland compositors.** The settings window is built for Wayland first (see below), but was
  only run under Xvfb so far.

## Wayland

The settings window (`fluxtuber-studio`) runs natively on Wayland, including Smithay-based
compositors, and falls back to X11:

- It draws on the CPU (tiny-skia through softbuffer), so it needs no GPU driver and never
  competes with the game or OBS for the GPU.
- The window's app id is `io.github.yellowhearth1.FluxTuber`, the same as the desktop file, so
  compositors show the right name and icon.
- File dialogs come from `zenity` or `kdialog`, which work on Wayland. Without either, a path
  field is shown instead.
- Dropping files onto the window is not available on Wayland (the windowing library does not
  support it there yet), so on Wayland the editor offers its "choose" buttons and the path field
  instead of a drop hint.
- The overlay is a browser source inside OBS, so it does not depend on the desktop at all.

## Next

In order: the effects constructor (`docs/effects/SPEC.md` §12; slice 2, the overlay player, is done, slice 3, the server's
effect library, can already import, list, export and delete effect files),
then the stages of [PLAN-PNGTUBER.md](PLAN-PNGTUBER.md): the streamer's own microphone,
expressions and hotkeys, richer animation, viewers on everyone's
avatar, rooms with guests' own microphones, physics, a full editor.

## Still missing for shared overlays

- Friends keep their own avatars: a friend uploads once and every streamer who has them sees
  the update.
- An avatar library per person with one active, switched by a reward, a hotkey or a local API.
- Overlay link options: alignment, names under avatars, cross-fade between silent and talking,
  hiding yourself from the group.
- A choice of GIF playback: always, from the start when someone talks, or once.
- Per-stream overrides of a friend's picture or effects.

Already done: only people in voice are shown, muted people are marked and can have their own
pictures, and people who are not on the list show their Fluxer profile picture.
