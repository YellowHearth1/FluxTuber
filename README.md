<p align="center">
  <a href="https://standforukraine.com/"><img src="docs/img/stand-with-ukraine.webp" alt="Stand with Ukraine" width="520"></a><br>
  <sub>Drawing by <a href="https://buffyhunter21.neocities.org/">BuffyHunter21</a>, <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>, scaled down</sub>
</p>

<p align="center">
  <b>Ukraine is defending itself against Russia's full-scale invasion.</b><br>
  Support the Armed Forces of Ukraine and humanitarian aid through vetted funds and charities:<br>
  <a href="https://standforukraine.com/"><b>standforukraine.com</b></a>
</p>

---

<div align="center">

# FluxTuber

**English** · [Українська](README.uk.md)

**A self-hosted PNGTuber suite: your avatar and your friends' avatars in OBS, with effects, costumes and viewer rewards, and Fluxer voice chat integration.**

<img alt="Rust 1.91+" src="https://img.shields.io/badge/Rust-1.91%2B-B7410E?style=for-the-badge&logo=rust&logoColor=white">
<img alt="axum web server" src="https://img.shields.io/badge/axum-web%20server-3645FF?style=for-the-badge">
<img alt="Artix | Arch Linux" src="https://img.shields.io/badge/Artix%20%7C%20Arch-Linux-10A0CC?style=for-the-badge&logo=artixlinux&logoColor=white">


<a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-1E5AA8?style=for-the-badge"></a>
<a href="README.uk.md"><img alt="UI: English, Українська" src="https://img.shields.io/badge/UI-English%20%C2%B7%20%D0%A3%D0%BA%D1%80%D0%B0%D1%97%D0%BD%D1%81%D1%8C%D0%BA%D0%B0-0057B7?style=for-the-badge"></a>
<img alt="Written by Claude (AI)" src="https://img.shields.io/badge/written%20by-Claude%20(AI)-D97757?style=for-the-badge&logo=claude&logoColor=white">
<img alt="Vibecoded from scratch" src="https://img.shields.io/badge/vibecoded-from%20scratch-8A2BE2?style=for-the-badge">
<a href="https://github.com/YellowHearth1/fluxtuber/pulls"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-2EA44F?style=for-the-badge"></a>

<img alt="Downloads" src="https://img.shields.io/github/downloads/YellowHearth1/fluxtuber/total?style=flat-square&label=downloads">
<img alt="Last commit" src="https://img.shields.io/github/last-commit/YellowHearth1/fluxtuber?style=flat-square&label=last%20commit">
<img alt="Stars" src="https://img.shields.io/github/stars/YellowHearth1/fluxtuber?style=flat-square&label=stars">
<img alt="Issues" src="https://img.shields.io/github/issues/YellowHearth1/fluxtuber?style=flat-square">
<img alt="Repository size" src="https://img.shields.io/github/repo-size/YellowHearth1/fluxtuber?style=flat-square&label=size">

</div>

> [!WARNING]
> **This software was written entirely by artificial intelligence.**
> All of its code and documentation were written by [Claude](https://claude.com/product/claude-code),
> a large language model made by [Anthropic](https://www.anthropic.com), at the request of the
> repository owner. Models used: **Claude Opus 5.5 (claude-opus-5-5)**, **Claude Opus 5.6 (claude-opus-5-6)**.
> Nobody has independently reviewed the code or audited it for security. Use it at your own risk
> and expect mistakes.

> [!NOTE]
> **Who made what.** The code is Claude's work: the owner did not write it and does not claim to
> have. The idea, the decisions about how everything should look and behave, and the testing
> belong to the owner, [YellowHearth1](https://github.com/YellowHearth1).
> The idea also stands on other people's work: [Discord Reactive Images](https://reactive.fugi.tech/) by Fugi, [PNGTuber Remix](https://github.com/MudkipWorld/PNGTuber-Remix) by MudkipWorld and [RahiTuber](https://github.com/ThomasR95/rahituber) by Rahisaurus. Thank you!

> [!CAUTION]
> **This is an experimental project.** It is run by a person who is not a programmer and cannot
> check the code by reading it — only by trying the program out. Things may break, change or
> disappear between versions (the current one is 0.0.1). There is no warranty of any kind;
> see [LICENSE](LICENSE).
> The stage is **alpha**. It stays alpha until the owner has learned the languages of the code or
> a community of developers reviews and improves it.

FluxTuber is a self-hosted PNGTuber suite. It runs on your own computer or server and puts avatars
on stream through a browser source in OBS: yours and your friends', with effects, costumes and
viewer rewards. It supports [Fluxer](https://fluxer.app/): the people in your Fluxer voice
channel appear on stream and bounce while they talk. Friends can come into your room with an
invite, and two FluxTuber rooms can link for a collab, also directly between the computers with
no domain.

> [!IMPORTANT]
> Version 0.0.1 is alpha. It works against test imitations of Fluxer, Twitch and SyrnykCast and
> has not been tried with the real services yet. What is tested and what is not:
> [docs/STATUS.md](docs/STATUS.md).

## What works now

- Your own avatar file format, `.fluxtuber`: two or four pictures, or a rig of many parts
  ([format description](docs/FORMAT.md)).
- A control page in Ukrainian and English: add friends by Fluxer ID, give them an avatar, show or
  hide them, upload avatar files, try everything with "hold to talk" test buttons.
- Import avatars from PNGTuber Remix (`.pngRemix`), PNGTuber Plus (`.save`) and RahiTuber (the
  `.xml` file together with its pictures) with the **Import an avatar** button. Their states
  become expressions and toggles, sprite sheets keep playing, parts that drag behind keep
  trailing, hair that flaps with the avatar's speed keeps flapping, and lip sync mouths become
  mouths for vowels. The page tells you what could not be carried over. An avatar you no longer need
  can be deleted, and brought back with one press.
- **Remove background** (chroma key) for any avatar, in the window or on the control page (which
  also lets you click the background on a preview): pick the colour, move the sliders, save.
  Works for green screens with shadows and for white paper.
- **Viewer rewards** from Twitch and SyrnykCast: a rule says "reward → effect → on whom" (one
  person, everyone, or whoever the viewer names). Eight built-in effects (shake, spin, jump,
  grow, hearts, tomato, hammer bonk and pat), your own effects from the effects editor, and
  costumes for a while. A reward can also change the expression or turn a toggle on for some
  seconds. Each rule has a pause, and another one for each viewer, the overall pace is limited,
  and there is a
  "Stop all effects" button and a list of recent rewards. Twitch connects with a code typed on
  any phone; SyrnykCast is approved in its creator panel. Tested against imitations of both
  services; not yet tried live.
- **Expressions and toggles**: an avatar can have several expressions (sleepy, grinning) and
  things that switch on their own (a cap, glasses). They are switched in the window, on the
  control page, by a reward or from [hotkeys, a Stream Deck or a script](docs/guide/control.md);
  one button can also step round all the expressions or a group of toggles.
- An OBS overlay with bounce, dimming, blinking and wobbling, sharp pixel art, parts that stay
  put while the avatar jumps, a jump when the expression changes, a squash on every blink,
  sprite sheets, tints, parts that go round the rainbow, parts that trail behind like hair, tails
  that bend, swing and wag, parts that lean from side to side like a plant, parts that rock like a pendulum, parts lit by a light
  through their normal maps, parts clipped to the picture under them, and the whole avatar with
  an outline, a soft shadow, a flickering aura, an old screen or hatching. The link can put the
  avatars at the left, in the middle or at the right, or each person in a place of their own
  dragged on a picture of the scene, label them with names, cross-fade pictures, start GIFs
  from the first frame and leave someone out ([guide](docs/guide/obs.md)).
- A **microphone page** for streaming without Fluxer voice: the avatar talks when the browser
  hears your microphone, can jump once, again and again, or higher when you are louder, and
  screams and shakes when you are very loud.
- An **avatar editor** for beginners: choose 2–7 whole pictures or full-canvas layers (body, mouth,
  eyes, swaying hair), watch a preview, save it to FluxTuber or download one file for friends.
  Empty layered drawings to start from come in sizes from 720p to 8K, and an avatar drawn too
  big can be shrunk in one step.
- A **settings backup** in one file (people, rewards, avatars, effects; no passwords or keys) and
  `fluxtuber restore` to move to another computer.
- **Fluxer voice**: a bot follows you into a voice channel and the overlay shows who is talking.
- A **settings window** (`fluxtuber-studio`, Rust + iced) in Ukrainian and English, with a simple
  step-by-step mode for beginners and a manual mode: the Fluxer bot, friends and avatars, the OBS
  link, rewards and a drawing guide. It also has the reward rule editor, the effects editor,
  building an avatar from pictures and arranging parts with the mouse, and a check of what
  works on this computer, with a report to copy.
- A **room for friends**: friends come in with an invite link through a public door (your own
  Caddy, a VPS or a tunnel), sign in with Fluxer and talk into their microphone right in the
  browser. You decide who comes in, or give a group one page for everyone, open or with your
  approval ([guide](docs/guide/room.md)).
- A **collab with another streamer who has FluxTuber too**: two rooms link, and both streams show
  the people of both, with their expressions, their voice and, if you allow it, the viewers'
  effects. With no domain too: a link by key connects the computers directly or through a relay
  (n0's public one or your own).
- The **control deck** («Пульт»): a tile for each expression, toggle, effect and the microphone,
  with a key combination you set. The keys also work while another window is in front: on X11, and on
  Wayland through the desktop's portal (KDE, GNOME 48 and later, Hyprland); elsewhere a tile
  gives a command for the desktop's own hotkeys. Gamepad buttons and MIDI pads can work the
  tiles too.
- **Camera**: FluxTuber follows your face itself with OpenSeeFace's models, or OpenSeeFace
  beside it does (OBS's virtual camera included either way), and the avatar blinks, opens its mouth and leans with your head. Parts with a "look" follow your head, your eyes,
  the mouse pointer, W A S D and the arrow keys as in a game, or a gamepad's left stick.
- **The microphone inside the program**, with no browser page, and built-in effect sounds under
  a free licence.
- Two example avatars, so you see it working before you draw anything.
- Installing as an Arch or Artix package, in Docker or Podman, services for dinit, OpenRC and
  systemd, and a "Start FluxTuber when I log in" switch on the control page.

## Try it

Simple step-by-step guides for drawing an avatar, OBS and viewer rewards: [guides](docs/guide/README.md).

Installing as an Arch or Artix package, in Docker or Podman: [guide](docs/INSTALL.md). Quickest
from the source code:

```sh
cargo run --release -p fluxtuber-server
```

Open <http://127.0.0.1:7878/>, press **Add example**, copy the OBS link into a Browser source
(1920 × 1080), and hold the test button.

## How light it is

Measured on 2026-12-17 on a 4-core 2.3 GHz processor, release builds (the idle server and the
connection by key again on 2026-12-27):

| What | Memory | CPU |
|---|---|---|
| `fluxtuber` server, idle | 15 MB | 0 % |
| The server with the connection by key waiting for a link | 23–27 MB | 0.2 % of one core |
| `fluxtuber` server, two people talking on and off twice a second | 10 MB | 0.3 % of one core |
| Settings window, open and checking the server every 3 s | 21 MB | 0.1 % |
| The window with the avatar editor and 1080 × 1080 pictures | 23 MB | 0 % while idle |
| Overlay page, two-or-four-picture avatar resting | 2 MB of JavaScript | 0.1 % of the page's thread |
| Overlay page, rig avatar with swaying parts | 2 MB of JavaScript | 3–5 % of the page's thread |

The overlay draws a new frame only when an avatar changes, so resting friends cost almost
nothing. Swaying parts move about 30 times a second while nobody talks (every frame while
someone talks), with transforms only. On 2026-12-21 that halved the cost of a swaying rig in
headless Chromium on another test machine (6.3 % → 3.4 % of the page's thread).

## Plans

A version for Windows, so that people who use PNGTuber Plus there can move over (both programs
already build for Windows and run in Wine, but not yet on a real Windows), several Fluxer servers at once
and an AppImage. Details: [plan](docs/PLAN-PNGTUBER.md), [status](docs/STATUS.md),
[requirements](docs/REQUIREMENTS.md), [architecture](docs/ARCHITECTURE.md).

## Credits

- [PNGTuber Remix](https://github.com/MudkipWorld/PNGTuber-Remix) by MudkipWorld and
  [RahiTuber](https://rahisaurus.itch.io/rahituber) by Tom Rule (Rahisaurus): FluxTuber reads their
  avatar files. The readers were written from scratch; no code, pictures or sample files of these
  programs are included, and FluxTuber is not affiliated with or endorsed by them.
- [Discord Reactive Images](https://reactive.fugi.tech/) by Fugi, thanked in the note above.
- The OBS overlay ships the [LiveKit](https://github.com/livekit/client-sdk-js) browser client
  (Apache-2.0) with the libraries built into it; the settings window uses a patched copy of
  [iced](https://github.com/iced-rs/iced)'s software renderer (MIT).

Licences of all of these: [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). FluxTuber's own
licence: [Apache-2.0](LICENSE).
