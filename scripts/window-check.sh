#!/bin/sh
# Drawing check for FluxTuber Studio on a virtual screen (Xvfb).
#
# The window is drawn by tiny-skia, which normally repaints only the parts it thinks changed.
# When it guesses wrong, old pixels stay on screen: traces after scrolling, ghost pictures,
# darker shadows or black patches. This script moves through the window like a person would
# (hover, click, scroll, switch pages, both themes) and after every step compares the window
# with a full repaint of the same window. Any difference is a drawing bug.
#
# Needs: Xvfb, xdotool, ImageMagick (import, compare). Run from the repository root:
#   sh scripts/window-check.sh [path/to/fluxtuber] [path/to/fluxtuber-studio]
# Build the release binaries first (cargo build --release): a debug build draws so slowly that
# a frame can still be on its way when the picture is taken.
# Pictures of a failed step are kept in $WINDOW_CHECK_OUT (default: a temporary folder).
set -eu
cd "$(dirname "$0")/.."

server=${1:-target/release/fluxtuber}
studio=${2:-target/release/fluxtuber-studio}
for tool in Xvfb xdotool import compare; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "window check: $tool is not installed, skipped"
        exit 0
    fi
done

work=$(mktemp -d)
out=${WINDOW_CHECK_OUT:-$work/shots}
mkdir -p "$out" "$work/data" "$work/cfg"
display=:$((90 + $$ % 9))
port=$((7900 + $$ % 90))
pids=""
cleanup() {
    for p in $pids; do kill "$p" 2>/dev/null || true; done
    if [ -z "${WINDOW_CHECK_OUT:-}" ]; then rm -rf "$work"; fi
}
trap cleanup EXIT INT TERM

Xvfb "$display" -screen 0 1280x900x24 >"$work/xvfb.log" 2>&1 &
pids="$pids $!"
"$server" --listen "127.0.0.1:$port" --data-dir "$work/data" >"$work/server.log" 2>&1 &
pids="$pids $!"
sleep 1
export DISPLAY="$display"

# Seconds to wait for a frame after each action.
pause=${WINDOW_CHECK_PAUSE:-1}
failed=0
steps=0
wid=""

# A full repaint: tiny-skia draws everything when the window gets a new size, so the
# window is grown by one pixel and set back.
full_repaint() {
    xdotool windowsize "$wid" 1081 720
    sleep "$pause"
    xdotool windowsize "$wid" 1080 720
    sleep "$pause"
}

# check NAME: compares the window as drawn now with a full repaint of it.
check() {
    steps=$((steps + 1))
    sleep "$pause"
    import -window "$wid" "$out/$1-drawn.png"
    full_repaint
    import -window "$wid" "$out/$1-full.png"
    diff=$(compare -metric AE "$out/$1-drawn.png" "$out/$1-full.png" "$out/$1-diff.png" 2>&1 || true)
    if [ "$diff" = "0" ]; then
        echo "  ok   $1"
        rm -f "$out/$1-drawn.png" "$out/$1-full.png" "$out/$1-diff.png"
    else
        echo "  FAIL $1: $diff pixels differ from a full repaint"
        failed=$((failed + 1))
    fi
}

# Menu items of the wide layout, from the top: Start, Voice, Microphone, Camera, OBS, Avatars,
# Pult, Room, Rewards, Effects, Guide, Settings.
menu_y="68 107 147 186 226 265 305 344 384 423 463 502"
menu() { echo "$menu_y" | cut -d' ' -f"$1"; }

run() { # run THEME
    XDG_CONFIG_HOME="$work/cfg" APP_LANG=uk APP_THEME="$1" \
        "$studio" --server "http://127.0.0.1:$port" >"$work/studio-$1.log" 2>&1 &
    studio_pid=$!
    pids="$pids $studio_pid"
    wid=$(xdotool search --sync --onlyvisible --name FluxTuber | head -1)
    sleep 2
    check "$1-start"
    for y in $menu_y; do
        xdotool mousemove 100 "$y"
        sleep 0.1
    done
    check "$1-menu-hover"
    page=1
    for name in start voice mic face obs avatars deck room rewards effects guide settings; do
        xdotool mousemove 100 "$(menu "$page")" click 1
        check "$1-$name"
        xdotool mousemove 600 400 click 5 click 5 click 5 click 5 click 5
        check "$1-$name-scrolled"
        xdotool mousemove 400 300 mousemove 600 500 mousemove 350 650
        check "$1-$name-hover"
        xdotool click 4 click 4 click 4 click 4 click 4
        check "$1-$name-back"
        page=$((page + 1))
    done
    # Rewards: open a new rule, then Escape must close it and leave the page as it was.
    xdotool windowfocus --sync "$wid"
    xdotool mousemove 100 "$(menu 9)" click 1 mousemove 314 314
    sleep "$pause"
    import -window "$wid" "$out/$1-rule-before.png"
    xdotool click 1
    check "$1-rule-open"
    xdotool key Escape
    sleep "$pause"
    import -window "$wid" "$out/$1-rule-after.png"
    steps=$((steps + 1))
    diff=$(compare -metric AE "$out/$1-rule-before.png" "$out/$1-rule-after.png" /dev/null 2>&1 || true)
    if [ "$diff" = "0" ]; then
        echo "  ok   $1-rule-escape"
        rm -f "$out/$1-rule-before.png" "$out/$1-rule-after.png"
    else
        echo "  FAIL $1-rule-escape: Escape did not close the rule ($diff pixels differ)"
        failed=$((failed + 1))
    fi
    # Avatars: open the avatar editor, scroll it, then Escape must close the empty editor.
    xdotool mousemove 100 "$(menu 6)" click 1 mousemove 371 654
    sleep "$pause"
    import -window "$wid" "$out/$1-editor-before.png"
    xdotool click 1
    check "$1-editor-open"
    xdotool mousemove 600 400 click 5 click 5 click 5 click 5 click 5
    check "$1-editor-scrolled"
    xdotool mousemove 371 654 key Escape
    # The page may keep a little of the editor's scroll once the editor is gone: back to the top.
    xdotool mousemove 600 400 click 4 click 4 click 4 click 4 click 4
    sleep "$pause"
    import -window "$wid" "$out/$1-editor-after.png"
    steps=$((steps + 1))
    diff=$(compare -metric AE "$out/$1-editor-before.png" "$out/$1-editor-after.png" /dev/null 2>&1 || true)
    if [ "$diff" = "0" ]; then
        echo "  ok   $1-editor-escape"
        rm -f "$out/$1-editor-before.png" "$out/$1-editor-after.png"
    else
        echo "  FAIL $1-editor-escape: Escape did not close the editor ($diff pixels differ)"
        failed=$((failed + 1))
    fi
    # Effects: open "Новий ефект", go to the picture step, then Escape must close the wizard.
    xdotool mousemove 100 "$(menu 10)" click 1 mousemove 600 600
    sleep "$pause"
    import -window "$wid" "$out/$1-wizard-before.png"
    xdotool mousemove 300 130 click 1
    check "$1-wizard-open"
    xdotool mousemove 299 196 click 1
    check "$1-wizard-picture"
    xdotool mousemove 600 600 key Escape
    sleep "$pause"
    import -window "$wid" "$out/$1-wizard-after.png"
    steps=$((steps + 1))
    diff=$(compare -metric AE "$out/$1-wizard-before.png" "$out/$1-wizard-after.png" /dev/null 2>&1 || true)
    if [ "$diff" = "0" ]; then
        echo "  ok   $1-wizard-escape"
        rm -f "$out/$1-wizard-before.png" "$out/$1-wizard-after.png"
    else
        echo "  FAIL $1-wizard-escape: Escape did not close the wizard ($diff pixels differ)"
        failed=$((failed + 1))
    fi
    # "Просто / Вручну" switch at the bottom of the menu.
    xdotool mousemove 145 686 click 1
    check "$1-manual"
    xdotool mousemove 60 686 click 1
    check "$1-simple"
    kill "$studio_pid" 2>/dev/null || true
    sleep 0.5
}

run dark
run light

echo "window check: $steps steps, $failed with drawing errors"
if [ "$failed" -gt 0 ]; then
    echo "pictures: $out"
    exit 1
fi
