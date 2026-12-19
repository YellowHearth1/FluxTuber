# Contributing to FluxTuber

Thank you for helping. Issues and pull requests are welcome in Ukrainian or English.

## Before you send a change

- Read the files you change and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- Run `sh scripts/check.sh`. It must pass: `cargo fmt`, clippy with zero warnings, all tests,
  the reproducible fixtures, the Node checks and a release build. Changes to the settings window
  must also pass `sh scripts/window-check.sh` (needs Xvfb, xdotool and ImageMagick).
- Keep each source file under about 600 lines; split it when it grows past that.

## Code

- Rust for the programs; plain JavaScript (no build step) for the browser pages.
- Code, comments and commit messages are in English. Every text a user sees exists in Ukrainian
  and English (`crates/fluxtuber-server/assets/i18n.js`, `crates/fluxtuber-studio/i18n/`), never
  in Russian.
- No `unwrap` on paths that user data can reach. Named constants explain their values.
- Dependencies are pinned with `=` and `Cargo.lock` is committed. Do not add or update a
  dependency in a pull request without asking first in an issue.

## Settings window (iced)

No shadows; button labels on one line; long names shortened with `widgets::short`; scroll bars
with their own lane; Escape closes editors. Do not remove `third_party/iced_tiny_skia` unless the
window check passes without it.

## File formats

- An avatar format change updates [docs/FORMAT.md](docs/FORMAT.md), the Python encoder in
  `tools/format/` and the fixtures together. A change that older readers would misread raises
  `format_version`.
- Importer changes update `tools/import/make_import_fixtures.py` and its fixtures together.
- Effect files follow [docs/effects/SPEC.md](docs/effects/SPEC.md) and pass
  `tools/effects/check_effects.py`.

## Other programs

Never copy code from PNGTuber Remix, RahiTuber or Fluxer. Code copied from any other project
keeps its licence and gets an entry in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Security

Never commit secrets, tokens or anyone's personal data. Report security problems privately, as
[SECURITY.md](SECURITY.md) explains.
