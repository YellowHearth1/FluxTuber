#!/usr/bin/env bash
# Builds a zip for Windows (x86_64) from Linux: the server, the settings window, a short
# README and the licences. Needs the Rust target x86_64-pc-windows-gnu and MinGW
# (gcc-mingw-w64-x86-64). It only builds; publishing is a separate step.
#   bash scripts/package-windows.sh [out-dir]    # default: target/windows in the repository
set -euo pipefail
caller=$PWD
cd "$(dirname "${BASH_SOURCE[0]}")/.."
target=x86_64-pc-windows-gnu
case "${1:-}" in
"") out=target/windows ;;
/*) out=$1 ;;
*) out="$caller/$1" ;;
esac

if ! rustup target list --installed 2>/dev/null | grep -qx "$target"; then
    echo "The Rust target $target is missing: rustup target add $target" >&2
    exit 1
fi
if ! command -v x86_64-w64-mingw32-gcc > /dev/null; then
    echo "MinGW is missing: install gcc-mingw-w64-x86-64 (mingw-w64-gcc on Arch)" >&2
    exit 1
fi

cargo build --release --locked --target "$target" -p fluxtuber-server -p fluxtuber-studio

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
name="FluxTuber-$version-windows-x86_64"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name"
cp "target/$target/release/fluxtuber.exe" "target/$target/release/fluxtuber-studio.exe" \
    packaging/windows/README.txt LICENSE THIRD-PARTY-NOTICES.md "$stage/$name/"
# Debug symbols only make the download bigger.
if command -v x86_64-w64-mingw32-strip > /dev/null; then
    x86_64-w64-mingw32-strip "$stage/$name"/*.exe
fi

# Only Windows' own libraries may be needed next to the programs; anything else would be
# missing on a fresh Windows.
if command -v x86_64-w64-mingw32-objdump > /dev/null; then
    for exe in "$stage/$name"/*.exe; do
        x86_64-w64-mingw32-objdump -p "$exe" | sed -n 's/^\tDLL Name: //p'
    done | sort -u | while read -r dll; do
        case "${dll,,}" in
        kernel32.dll | user32.dll | gdi32.dll | advapi32.dll | ws2_32.dll | ntdll.dll | \
            shell32.dll | ole32.dll | oleaut32.dll | bcrypt.dll | userenv.dll | crypt32.dll | \
            secur32.dll | ncrypt.dll | iphlpapi.dll | winmm.dll | imm32.dll | dwmapi.dll | \
            uxtheme.dll | comctl32.dll | comdlg32.dll | msvcrt.dll | api-ms-win-*.dll | \
            dbghelp.dll | winhttp.dll | setupapi.dll | cfgmgr32.dll | propsys.dll | \
            shlwapi.dll | version.dll | hid.dll | opengl32.dll | d3d11.dll | dxgi.dll | \
            mswsock.dll | powrprof.dll | netapi32.dll | rpcrt4.dll | mfplat.dll | \
            dnsapi.dll | ucrtbase.dll | psapi.dll | wtsapi32.dll | mpr.dll | \
            bcryptprimitives.dll | combase.dll | ktmw32.dll | mmdevapi.dll)
            ;;
        *)
            echo "The programs need $dll, which is not part of Windows" >&2
            exit 1
            ;;
        esac
    done
fi

mkdir -p "$out"
zipfile="$(cd "$out" && pwd)/$name.zip"
rm -f "$zipfile"
(cd "$stage" && zip -q -r -9 "$zipfile" "$name")
echo "$zipfile"
