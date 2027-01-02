# Third-party notices

FluxTuber includes or links the third-party code listed below. Each keeps its own licence.

## Drawing by BuffyHunter21

`docs/img/stand-with-ukraine.webp`, the banner at the top of the README, is drawn by [BuffyHunter21](https://buffyhunter21.neocities.org/).
Licence: CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>). Changes: scaled down and converted to WebP.
The licence of the code does not cover the drawing.

## Included copies

- **iced_tiny_skia** 0.14.1 by Héctor Ramón and the iced contributors (MIT), the software
  renderer of the settings window. A copy with one change (full repaint on every frame) is in
  `third_party/iced_tiny_skia`, with its licence in `LICENSE` and the change in `PATCH.md`.
- **livekit-client** 2.26.3 by LiveKit, Inc. (Apache-2.0), the browser client the OBS overlay
  uses for voice activity. It is copied unchanged into `crates/fluxtuber-server/assets/vendor/`,
  with its licence in `LICENSE-livekit-client` and its source and checksums in `README.md`.
  The minified file also contains code from `@livekit/protocol`, `@livekit/mutex` and
  `@bufbuild/protobuf` (Apache-2.0; parts of `@bufbuild/protobuf` BSD-3-Clause, Copyright 2008
  Google Inc.), `events`, `loglevel`, `machina`, `sdp-transform`, `sdp` and `jose` (MIT),
  `webrtc-adapter` (BSD-3-Clause) and `tslib` (0BSD). LiveKit's NOTICE and the full licence text
  of each of them are in `crates/fluxtuber-server/assets/vendor/LICENSES-bundled.md`.

## Rust dependencies

Rust dependencies are listed in `Cargo.lock`. All are under permissive licences (MIT,
Apache-2.0, ISC, BSD, Zlib, Unicode-3.0, BSL-1.0, Unlicense, CC0, MIT-0 or
CDLA-Permissive-2.0, mostly as a choice), checked with `cargo deny check licenses` on 2026-12-19. The microphone inside the program
added **cpal** (Apache-2.0), **alsa** (Apache-2.0 or MIT), **alsa-sys** (MIT) and
**dasp_sample** (MIT or Apache-2.0) on 2026-12-25, checked by hand; the server links ALSA's
own library (alsa-lib, LGPL-2.1) from the system. QR codes of invite links in the studio added
**qrcode** (MIT or Apache-2.0, no dependencies of its own) the same day, checked by hand.
Collabs between two FluxTubers added **ed25519-dalek** and **curve25519-dalek** (BSD-3-Clause),
**curve25519-dalek-derive**, **ed25519**, **signature** and a second **sha2** (MIT or
Apache-2.0) the same day, also checked by hand.
Collabs by key added **iroh** 1.7.0 and the crates it brings (MIT or Apache-2.0 for most, a few
MIT, BSD-2-Clause, BSD-3-Clause, Zlib, CC0 or Unlicense, all as a choice or permissive) on
2026-12-26, 129 new crate versions in `Cargo.lock`, all from crates.io and checked by hand.
FluxTuber's own face tracking added **tract-onnx** 0.23.12 by Sonos and the crates it brings
(MIT or Apache-2.0 for most, a few MIT, Apache-2.0, Unlicense or BlueOak-1.0.0, all as a choice
or permissive), and **linuxvideo** 0.3.5 with **uoctl** (0BSD) on 2026-12-27: 51 and 3 new crate
versions, all from crates.io and checked by hand; no version already in `Cargo.lock` changed. The
same day, cameras that send MJPEG brought in **zune-jpeg** and **zune-core** (MIT, Apache-2.0
or Zlib), the JPEG decoder of the **image** crate FluxTuber already uses.
Key combinations through the desktop's portal on Wayland added **zbus** 5.19.0 and the crates
it brings (**zvariant**, **zbus_names**, **zcheapstr**, **endi**, **memoffset** and
**uds_windows**: MIT; **enumflags2**, **async-broadcast**, **event-listener**, **ordered-stream**,
**serde_repr**, **uuid**, **hex**, **async-trait** and **async-recursion**: MIT or Apache-2.0)
on 2026-12-27, 21 new crate versions, all from crates.io and checked by hand; no version
already in `Cargo.lock` changed.
Key combinations outside the window on Windows added **global-hotkey** 0.11.0 (MIT or
Apache-2.0, from the Tauri project) and the crates it brings (**crossbeam-channel**,
**keyboard-types** and **windows-sys** 0.59: MIT or Apache-2.0) on 2027-01-02, for Windows builds
only, all from crates.io and checked by hand; no version already in `Cargo.lock` changed.
FluxTuber has no binary releases yet; a release that ships binaries will carry the full licence
text of every Rust dependency it links.
**aws-lc-rs** carries ISC, Apache-2.0, MIT and BSD-3-Clause notices, and the trusted
certificate list comes from **webpki-roots** (CDLA-Permissive-2.0, from Mozilla's CA list).

## Face models

FluxTuber's own face tracking runs the face and landmark models of **OpenSeeFace** by Emiliana
(BSD-2-Clause). FluxTuber does not ship them: the streamer downloads them in the settings window
(from OpenSeeFace's repository on GitHub, at one fixed commit, checked by SHA-256) or copies them
from their own OpenSeeFace. They are used as they are; FluxTuber only splits onnxruntime's fused
convolutions back into a convolution and its activation when it loads them, which leaves every
number unchanged. The code that runs them and reads their output is FluxTuber's own.

## File format compatibility

FluxTuber reads the avatar files of other programs so that a streamer can bring an avatar over.
The readers were written from scratch from the files' observable structure and the programs'
documented behaviour. No code, pictures or sample files of these programs are part of FluxTuber,
so their licences, which cover their own software, place no conditions on it. FluxTuber is not
affiliated with or endorsed by these projects; their names are used only to say which files it
reads. The test files in `crates/fluxtuber-import/tests/fixtures/` are made by FluxTuber's own
`tools/import/make_import_fixtures.py`, and the pictures in them are plain generated shapes.

- **PNGTuber Remix** by MudkipWorld (<https://github.com/MudkipWorld/PNGTuber-Remix>), custom
  licence, Copyright (c) 2026 MudkipWorld. FluxTuber imports its `.pngRemix` files
  (`crates/fluxtuber-import/src/remix.rs`).
- **RahiTuber** by Rahisaurus (Tom Rule) (<https://github.com/ThomasR95/rahituber>), BSD-style
  licence, Copyright (c) 2025 Rahisaurus. FluxTuber imports its `.xml` layer sets together with
  their pictures (`crates/fluxtuber-import/src/rahituber.rs`).
- **Krita** (<https://krita.org/>), GPL-3.0-or-later. FluxTuber reads the `.kra` files Krita saves
  (`crates/fluxtuber-import/src/kra.rs`): the layer list, the tile layout and LZF compression,
  written from the file layout itself; no Krita code is used.
- **OpenRaster** (<https://www.openraster.org/>), an open file format for layered drawings that
  Krita, GIMP and MyPaint save. FluxTuber reads `.ora` files by the published specification
  (`crates/fluxtuber-import/src/ora.rs`).
- **PSD**, Adobe's layered image format, which Photoshop, Krita, GIMP and Photopea save. FluxTuber
  reads layered 8-bit RGB `.psd` files by Adobe's published file format description
  (`crates/fluxtuber-import/src/psd.rs`); no other program's code is used.
- **Godot Engine** (<https://godotengine.org>), MIT licence, Copyright (c) 2014-present Godot Engine
  contributors, Copyright (c) 2007-2014 Juan Linietsky, Ariel Manzur. `.pngRemix` files are stored
  in Godot 4's binary `Variant` encoding; `crates/fluxtuber-import/src/godot.rs` reads it by the
  encoding rules, without Godot code.

The README thanks these projects and Discord Reactive Images by Fugi
(<https://reactive.fugi.tech/>). Discord Reactive Images is a hosted service with no published
source code; nothing of it is part of FluxTuber.
