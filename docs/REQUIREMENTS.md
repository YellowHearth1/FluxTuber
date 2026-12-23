# Requirements

Every request of the maintainer, numbered, with its state. Status: **done**, **partly**, **planned**,
**research**. New requests are appended; numbers never change.

Source: the maintainer's requests, from 2026-12-17 on.

## Product

| # | Requirement | Status |
|---|---|---|
| R1 | A self-hosted PNGTuber program (since 2026-12-20 described as a **self-hosted PNGTuber suite with Fluxer integration**), where the people in a voice channel appear on stream. Avatars are shown through a browser source in OBS. | partly (overlay works with test buttons) |
| R2 | Written in **Rust**. | done |
| R3 | Show the avatar of each person in the Fluxer voice channel while they talk. | planned (needs the Fluxer voice watcher, see ARCHITECTURE §3) |
| R4 | Remember participants by **Fluxer user ID**, so they are set up once. | done (roster.json) |
| R5 | Show / hide each participant with a checkbox. | done |
| R6 | Avatar kinds: **2 frames** (silent, talking), **4 frames** (+ blink), and **multi-part rigs** like PNGTuber Remix and RahiTuber. | done in format and overlay; editor planned |
| R7 | Effects: bounce on talk, brighten on talk, dim when silent, blink, wobble; more animations later. | partly |
| R8 | **Chroma key**: remove a green background from uploaded pictures. | done ("Remove background" panel with live preview; `chroma_key` in the format; also white paper) |
| R9 | Redeem effects (pet the avatar, throw a tomato, …) drawn on top of the right avatar wherever it is on the scene. | done (8 built-in effects plus own ones from the wizard, the editor or a `.fluxtuber-effect` file; costumes; queued per avatar, "stop all") |
| R10 | Redeems from **Twitch** (EventSub) and **SyrnykCast** (app API). | done against mocks; live test with the maintainer's accounts pending |
| R11 | The streamer can use FluxTuber for their own PNGTuber (local microphone) or not use it for themselves at all. | planned |
| R12 | Import **PNGTuber Remix** (`.pngRemix`) and **RahiTuber** (XML) avatars. | done (`fluxtuber-import`, "Import an avatar" button); states become expressions or toggles, see RESEARCH §3–4 |
| R13 | Own portable avatar file that friends can make (parts or 2–4 frames) and send as one file ready to import. | done (`.fluxtuber`, docs/FORMAT.md) |
| R14 | Collect ideas for the features streamers expect. | done (docs/PLAN-PNGTUBER.md §2) |
| R15 | Packaging: Docker and Podman, PKGBUILD for Arch-based systems, autostart script, consider AppImage. | done except AppImage: container image (built and run here), PKGBUILD (steps run outside makepkg; not built on Artix yet), dinit/OpenRC/systemd services, "start when I log in" switch and `fluxtuber autostart` (docs/INSTALL.uk.md) |
| R16 | The program opens its own ports where possible. | planned, opt-in only (see ARCHITECTURE §6) |
| R17 | Very simple guides: connect Twitch and Fluxer; draw a multi-part avatar step by step with canvas presets 720p / 1080p / 2K / 4K and the size of each part. | done: guides in `docs/guide/` (avatar, OBS, rewards); Fluxer voice guide comes with the bot |
| R18 | An avatar constructor easier than Remix and RahiTuber for complete beginners. | done: `/editor` builds frames and layered avatars from pictures, no drawing or dragging |
| R19 | Keep the code in a public GitHub repository with regular pushes. | in progress |
| R20 | Follow the project's engineering guidelines (tests, checks, plain docs). | ongoing |
| R21 | Think about how a friend could choose an avatar once and have it shown on every streamer's stream. | research (ARCHITECTURE §5) |

## Access model

| # | Requirement | Status |
|---|---|---|
| R22 | **Private mode** (no public address or VPS): the streamer runs the server and sets everything up alone: gives each friend an avatar and redeems. | partly (avatars yes, redeems planned) |
| R23 | In private mode a friend is chosen by typing the Fluxer ID, **or by picking from the icons of people in the voice channel now, or from the member list of a server**. | typing done; picking planned (needs the Fluxer bot) |
| R24 | With a public address or VPS the host chooses: **open** (anyone signs in with Fluxer and sets their own PNGTuber avatar for shared streams) or **moderated** (the host decides who is let in). | planned; the server refuses these modes until sign-in exists |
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
| R29 | Set everything up in **one separate native program on Rust + iced**, not in a browser tab: avatars (PNGTuber), viewer rewards, and a step-by-step guide on what to draw, where to put it and how to tune it. Many features, still simple for beginners. | started (ARCHITECTURE §9) |
| R30 | Like SyrnykCast: a **manual setup** and a **guided script** for beginners side by side. | planned in the studio ("Просто" / "Вручну") |
| R31 | All in Rust where possible, small and fast, **no effect on stream performance**. Measure memory and CPU when idle and while animating. | measuring planned |
| R32 | A Fluxer bot the maintainer can make from a phone, so voice works without a separate tool. | bot and voice done in the server; setup page comes in the studio |
| R33 | The settings window must not have the bugs of an earlier iced window the maintainer used: traces or ghost pictures after redraws, darkening shadows, black screens, scrollbars over content, squeezed buttons, overflowing names, blank labels, editors that Escape does not close. | done 2026-12-18: drawing check (68 steps), fixes, Escape closes the rule editor |
| R34 | FluxTuber works as a standalone PNGTuber program: solo (own microphone) and shared, with Fluxer as one of several voice sources. | planned, `docs/PLAN-PNGTUBER.md` stage A |
| R35 | The solo PNGTubing features listed in `docs/PLAN-PNGTUBER.md` §2, in stages. | planned, stages B to H |
| R36 | Simple, medium and detailed avatar models in one file format and one editor. | planned, stages C, F, G |
| R37 | Viewers can affect the streamer's avatar and friends' avatars (expressions, toggles, throws, part motion, effects); effects on a friend's own stream need the friend's consent. | planned, stage D; reward rules already edited in the studio |
| R38 | Instance voice: the host's server learns who speaks from each guest's own microphone, sending only speaking state and loudness, never audio. | planned, `docs/instance-voice/DESIGN.md` stage E2 |
| R39 | Fluxer-bot voice and instance voice both exist; the host turns on either or both and picks the source per person. | planned, stage E2 |
| R40 | Guests join by an invite link, sign in only with Fluxer, wait for the host's approval, and upload their own avatars. | planned, stage E1 |
| R41 | Two self-hosted instances can link after both hosts approve, and each shows the other's people and avatars on screen. | planned, stage E4 |
