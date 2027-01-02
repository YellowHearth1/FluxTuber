#!/bin/sh
# Every check a change must pass before it is pushed. Run from the repository root:
#   sh scripts/check.sh
set -eu
cd "$(dirname "$0")/.."

echo "== format fixtures are reproducible (independent Python encoder)"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
python3 -I tools/format/make_fixtures.py "$tmp"
for f in frames_basic rig_basic; do
    cmp "$tmp/$f.fluxtuber" "crates/fluxtuber-format/tests/fixtures/$f.fluxtuber"
done

echo "== import fixtures are reproducible (independent Python encoder)"
python3 -I tools/import/make_import_fixtures.py "$tmp/import"
diff -r "$tmp/import" crates/fluxtuber-import/tests/fixtures

echo "== shell scripts parse"
for f in scripts/*.sh; do bash -n "$f"; done

echo "== cargo fmt"
cargo fmt --all -- --check
echo "== cargo clippy"
cargo clippy --workspace --all-targets --locked -- -D warnings
echo "== cargo test"
cargo test --workspace --locked
# The Windows version (docs/PLAN-PNGTUBER.md, Stage I) is kept building: clippy for Windows when
# its Rust target and the MinGW C compiler some libraries need are installed.
if rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu &&
    command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
    echo "== cargo clippy for Windows"
    cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings
else
    echo "== Windows: the x86_64-pc-windows-gnu target or MinGW is not installed, skipped"
fi
echo "== effect files (docs/effects, plan stage D)"
python3 -I tools/effects/check_effects.py docs/effects/builtin docs/effects/examples >/dev/null
echo "== JavaScript syntax"
if command -v node >/dev/null 2>&1; then
    for f in crates/fluxtuber-server/assets/*.js; do node --check "$f"; done
    node tools/import/zip_js_check.js "$tmp/browser.zip"
    python3 -I tools/import/zip_js_verify.py "$tmp/browser.zip"
    node tools/chroma/run_chroma.js > "$tmp/chroma.json"
    python3 -I tools/chroma/reference.py "$tmp/chroma.json"
    node tools/effects/core_check.js
    node tools/effects/effects_check.js
    node tools/effects/costumes_check.js
    node tools/editor/texts_check.js crates/fluxtuber-server/assets
    node tools/overlay/voice_check.js crates/fluxtuber-server/assets >/dev/null
    node tools/overlay/voice_room_check.js crates/fluxtuber-server/assets >/dev/null
    node tools/overlay/expressions_check.js crates/fluxtuber-server/assets >/dev/null
    node tools/overlay/sheets_check.js crates/fluxtuber-server/assets
    node tools/overlay/rainbow_check.js crates/fluxtuber-server/assets
    node tools/overlay/drag_check.js crates/fluxtuber-server/assets
    node tools/overlay/bounce_check.js crates/fluxtuber-server/assets
    node tools/overlay/bend_check.js crates/fluxtuber-server/assets
    node tools/overlay/shade_check.js crates/fluxtuber-server/assets
    node tools/overlay/mouths_check.js crates/fluxtuber-server/assets
    node tools/overlay/vowel_ear_check.js crates/fluxtuber-server/assets
    node tools/editor/editor_check.js "$tmp/editor"
    for f in frames rig; do
        python3 -I tools/format/check_archive.py "$tmp/editor/$f.fluxtuber"
        cargo run -q --locked -p fluxtuber-format --example describe -- "$tmp/editor/$f.fluxtuber"
    done
else
    echo "node is not installed, skipped"
fi
echo "== release build"
cargo build --release --locked
echo "== window drawing (Xvfb)"
sh scripts/window-check.sh
echo "All checks passed."
