# Requirements

Every request of the maintainer, numbered, with its state. Status: **done**, **partly**, **planned**,
**research**. New requests are appended; numbers never change.

Source: the maintainer's requests, from 2026-12-17 on.

## Product

| # | Requirement | Status |
|---|---|---|
| R1 | A self-hosted PNGTuber program (since 2026-12-20 described as a **self-hosted PNGTuber suite with Fluxer integration**), where the people in a voice channel appear on stream. Avatars are shown through a browser source in OBS. | done against imitations of Fluxer, Twitch and SyrnykCast; not yet tried with the real services  |
| R2 | Written in **Rust**. | done |
| R3 | Show the avatar of each person in the Fluxer voice channel while they talk. | done (the Fluxer bot follows the streamer into voice); tried against an imitation of Fluxer only  |
| R4 | Remember participants by **Fluxer user ID**, so they are set up once. | done (roster.json) |
| R5 | Show / hide each participant with a checkbox. | done |
| R6 | Avatar kinds: **2 frames** (silent, talking), **4 frames** (+ blink), and **multi-part rigs** like PNGTuber Remix and RahiTuber. | done (format, overlay and the studio's editors)  |
| R7 | Effects: bounce on talk, brighten on talk, dim when silent, blink, wobble; more animations later. | done; the full list of effects is in STATUS.md  |
| R8 | **Chroma key**: remove a green background from uploaded pictures. | done ("Remove background" panel with live preview; `chroma_key` in the format; also white paper) |
| R9 | Redeem effects (pet the avatar, throw a tomato, …) drawn on top of the right avatar wherever it is on the scene. | done (8 built-in effects plus own ones from the wizard, the editor or a `.fluxtuber-effect` file; costumes; queued per avatar, "stop all") |
| R10 | Redeems from **Twitch** (EventSub) and **SyrnykCast** (app API). | done against mocks; live test with the maintainer's accounts pending |
| R11 | The streamer can use FluxTuber for their own PNGTuber (local microphone) or not use it for themselves at all. | done (the microphone page, and the microphone inside the program since 2026-12-25)  |
| R12 | Import **PNGTuber Remix** (`.pngRemix`) and **RahiTuber** (XML) avatars. | done (`fluxtuber-import`, "Import an avatar" button); states become expressions or toggles, see RESEARCH §3–4 |
| R13 | Own portable avatar file that friends can make (parts or 2–4 frames) and send as one file ready to import. | done (`.fluxtuber`, docs/FORMAT.md) |
| R14 | Collect ideas for the features streamers expect. | done (docs/PLAN-PNGTUBER.md §2) |
| R15 | Packaging: Docker and Podman, PKGBUILD for Arch-based systems, autostart script, consider AppImage. | done except AppImage: container image (built and run here), PKGBUILD (steps run outside makepkg; not built on Artix yet), dinit/OpenRC/systemd services, "start when I log in" switch and `fluxtuber autostart` (docs/INSTALL.uk.md) |
| R16 | The program opens its own ports where possible. | planned, opt-in only (see ARCHITECTURE §6) |
| R17 | Very simple guides: connect Twitch and Fluxer; draw a multi-part avatar step by step with canvas presets 720p / 1080p / 2K / 4K and the size of each part. | done: guides in `docs/guide/` (avatar, OBS, rewards, Fluxer voice, room, camera, control)  |
| R18 | An avatar constructor easier than Remix and RahiTuber for complete beginners. | done: `/editor` builds frames and layered avatars from pictures, no drawing or dragging |
| R19 | Keep the code in a public GitHub repository with regular pushes. | ongoing: public repository, pushed after every checked step  |
| R20 | Follow the project's engineering guidelines (tests, checks, plain docs). | ongoing |
| R21 | Think about how a friend could choose an avatar once and have it shown on every streamer's stream. | partly: linked rooms pass each other's avatars on (collabs, DESIGN §7); signed avatar records that reach every stream are not built  |

## Access model

| # | Requirement | Status |
|---|---|---|
| R22 | **Private mode** (no public address or VPS): the streamer runs the server and sets everything up alone: gives each friend an avatar and redeems. | done (avatars and rewards)  |
| R23 | In private mode a friend is chosen by typing the Fluxer ID, **or by picking from the icons of people in the voice channel now, or from the member list of a server**. | done: typing the ID, people in voice now («Друзі в голосі»), and a community's member list, read by the bot (up to 5000 people); not yet tried with the real Fluxer |
| R24 | With a public address or VPS the host chooses: **open** (anyone signs in with Fluxer and sets their own PNGTuber avatar for shared streams) or **moderated** (the host decides who is let in). | done 2026-12-29: `--access open` or `moderated` gives the public door a lasting page `/join` (room guide, section 5) |
| R25 | Redeem effects (Twitch or SyrnykCast) target a person **by Fluxer ID**. | done (fixed ID, everyone, or the name/ID the viewer types, with a fallback) |
| R26 | Add, on our own judgement, the pieces the maintainer did not think of so the single program is complete. | list in ARCHITECTURE §7 |

## Kept from the first brief

- In open and moderated modes a guest may change only their own avatar; redeems that act on an
  avatar are set up by the streamer whose channel pays for them, never by guests (privacy rule of
  the first brief).
- Public sign-in uses the guest's own Fluxer account (OAuth, `identify` scope only).

## Product framing

| # | Requirement | Status |
|---|---|---|
| R27 | FluxTuber is a **decentralised self-hosted service for shared PNGTubing in Fluxer** that also works fully on its own. Each instance is independent; instances can share avatars (ARCHITECTURE §5). | direction set |
| R28 | Keep the status notes current (`docs/STATUS.md`) so anyone can pick up the work. | done |

## Settings app and speed

| # | Requirement | Status |
|---|---|---|
| R29 | Set everything up in **one separate native program on Rust + iced**, not in a browser tab: avatars (PNGTuber), viewer rewards, and a step-by-step guide on what to draw, where to put it and how to tune it. Many features, still simple for beginners. | done (`fluxtuber-studio`, ARCHITECTURE §9)  |
| R30 | Like SyrnykCast: a **manual setup** and a **guided script** for beginners side by side. | done («Просто» and «Вручну» in the studio)  |
| R31 | All in Rust where possible, small and fast, **no effect on stream performance**. Measure memory and CPU when idle and while animating. | done: measured on 2026-12-17 and 2026-12-27 (README, «How light it is»)  |
| R32 | A Fluxer bot the maintainer can make from a phone, so voice works without a separate tool. | done: bot and voice in the server, set up on the studio's «Голос Fluxer» page; live test pending  |
| R33 | The settings window must not have the bugs of an earlier iced window the maintainer used: traces or ghost pictures after redraws, darkening shadows, black screens, scrollbars over content, squeezed buttons, overflowing names, blank labels, editors that Escape does not close. | done 2026-12-18: drawing check (68 steps), fixes, Escape closes the rule editor |
| R34 | FluxTuber works as a standalone PNGTuber program: solo (own microphone) and shared, with Fluxer as one of several voice sources. | done (solo with the microphone page or the microphone inside the program; Fluxer optional)  |
| R35 | The solo PNGTubing features listed in `docs/PLAN-PNGTUBER.md` §2, in stages. | partly: stages B to D done, C mostly, F and H in part (PLAN-PNGTUBER.md §4)  |
| R36 | Simple, medium and detailed avatar models in one file format and one editor. | partly: all three levels in one format; the editor covers assembling and arranging (editor/ASSEMBLY-EDITOR.md)  |
| R37 | Viewers can affect the streamer's avatar and friends' avatars (expressions, toggles, throws, part motion, effects); effects on a friend's own stream need the friend's consent. | done (stage D); effects from a linked room's viewers play only when its host ticks that for the link  |
| R38 | Instance voice: the host's server learns who speaks from each guest's own microphone, sending only speaking state and loudness, never audio. | done (stage E2): browser microphone page and the FluxTuber app send speaking state and level only  |
| R39 | Fluxer-bot voice and instance voice both exist; the host turns on either or both and picks the source per person. | done: «Звідки брати голос» per person  |
| R40 | Guests join by an invite link, sign in only with Fluxer, wait for the host's approval, and upload their own avatars. | done (stage E1), tried against an imitation of Fluxer  |
| R41 | Two self-hosted instances can link after both hosts approve, and each shows the other's people and avatars on screen. | done (stage E4): over the public door, and since 2026-12-26 by key with no domain  |

## Answers of 2026-12-26

| # | Requirement | Status |
|---|---|---|
| R42 | Key combinations set in the program, and clickable tiles. | done (the studio's «Пульт»; outside the window on X11, on Wayland through the desktop's GlobalShortcuts portal where it has one, or the desktop's own hotkeys running a command) |
| R43 | Built-in effect sounds under a free licence. | done (six sounds made by FluxTuber itself) |
| R44 | The streamer chooses who may take off a costume worn "until I take it off": a reward, a chat command, a donation on their platform, or only the streamer. | done |
| R45 | A thrown item may fly past instead of hitting, and whether it may miss at all is a setting. | done |
| R46 | A linked friend's guests show at once, with a "do not show" tick. | done |
| R47 | Relays for the connection by key are on by default. | done (n0's public relays; own relay or none on the same switch) |
| R48 | No Discord integration at all. | kept: none is built |
| R49 | Face tracking both through a camera set up in OBS and with the program's own recognition of the eyes and other movements. | done, not yet tried with a real camera: OpenSeeFace beside FluxTuber (any camera, OBS's virtual camera included), or FluxTuber itself with OpenSeeFace's models on a V4L2 camera, the virtual camera too, with the eyes' look for parts with a «look» either way |
| R50 | Test the import with the maintainer's PNGTuber Plus avatar and the sample avatars of the RahiTuber and Remix repositories. | done for Remix (12 demos, their tails bend since 2026-12-27) and the PNGTuber Plus avatar; the RahiTuber repository has none |
| R51 | Release 0.0.1 only after the maintainer's own check on their computer, after 2027-01-08. | waiting |

## Requests of 2026-12-30

| # | Requirement | Status |
|---|---|---|
| R52 | Open PNGTuber Remix, PNGTuber Plus and RahiTuber files and do what those programs do with them, and more besides. | done for what an avatar shows and how it moves ([bringing an avatar over](guide/bring-avatar.md)); of the programs' own settings files, PNGTuber Plus's `settings.pngtp` is read (the jump, the blink and a jump on a costume change); not yet tried on a real RahiTuber file |
| R53 | A PNGTuber Plus file becomes FluxTuber's own file with the same look, in the most compact and fastest form. | done: pictures are cut to what is drawn and shared where the save repeats them |
| R54 | A Windows version in the plans, so that people who use PNGTuber Plus there can move over. | planned: [PLAN-PNGTUBER.md](PLAN-PNGTUBER.md) Stage I; both programs build for Windows, with their icon and Windows' own file windows, but have not run there yet |
