#!/usr/bin/env bash
# Checks the packaging files without installing anything:
# - runs the PKGBUILD's prepare, build and package steps the way makepkg does, into a temporary
#   folder, and compares the file list with the expected one (check() is skipped: check.sh runs
#   the tests);
# - checks shell syntax of the OpenRC service, the systemd unit with systemd-analyze and the
#   compose file with docker or podman, when those tools are installed.
# The container image itself: build and run it as packaging/container/Containerfile says.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
root=$PWD

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/src" "$work/pkg" "$work/pkg-studio"

# The PKGBUILD makes two packages; makepkg runs each package_* function with its own pkgdir and
# pkgname.
(
  startdir="$root/packaging/arch" srcdir="$work/src"
  export startdir srcdir
  # shellcheck source=/dev/null
  source "$root/packaging/arch/PKGBUILD"
  prepare
  build
  pkgdir="$work/pkg" pkgname=fluxtuber package_fluxtuber
  pkgdir="$work/pkg-studio" pkgname=fluxtuber-studio package_fluxtuber-studio
)

expected="etc/dinit.d/fluxtuber
etc/init.d/fluxtuber
usr/bin/fluxtuber
usr/lib/systemd/system/fluxtuber.service
usr/lib/sysusers.d/fluxtuber.conf
usr/lib/tmpfiles.d/fluxtuber.conf
usr/share/doc/fluxtuber/INSTALL.md
usr/share/doc/fluxtuber/INSTALL.uk.md
usr/share/doc/fluxtuber/README.md
usr/share/doc/fluxtuber/README.uk.md
usr/share/licenses/fluxtuber/LICENSE
usr/share/licenses/fluxtuber/THIRD-PARTY-NOTICES.md"
actual=$(cd "$work/pkg" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
if [[ $actual != "$expected" ]]; then
  diff <(echo "$expected") <(echo "$actual") || true
  echo "PKGBUILD installs other files than expected" >&2
  exit 1
fi
[[ -x $work/pkg/usr/bin/fluxtuber && -x $work/pkg/etc/init.d/fluxtuber ]]
"$work/pkg/usr/bin/fluxtuber" --version
expected_studio="usr/bin/fluxtuber-studio
usr/share/applications/io.github.yellowhearth1.FluxTuber.desktop
usr/share/icons/hicolor/scalable/apps/io.github.yellowhearth1.FluxTuber.svg
usr/share/licenses/fluxtuber-studio/LICENSE
usr/share/metainfo/io.github.yellowhearth1.FluxTuber.metainfo.xml"
actual_studio=$(cd "$work/pkg-studio" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
if [[ $actual_studio != "$expected_studio" ]]; then
  diff <(echo "$expected_studio") <(echo "$actual_studio") || true
  echo "PKGBUILD installs other files than expected for the settings window" >&2
  exit 1
fi
[[ -x $work/pkg-studio/usr/bin/fluxtuber-studio ]]
echo "PKGBUILD: files as expected"

for service in packaging/services/openrc/*; do
  sh -n "$service"
done
echo "OpenRC services: syntax ok"

if command -v systemd-analyze >/dev/null && id fluxtuber >/dev/null 2>&1; then
  unit="$work/fluxtuber.service"
  sed "s|/usr/bin/fluxtuber|$work/pkg/usr/bin/fluxtuber|" packaging/services/systemd/fluxtuber.service > "$unit"
  systemd-analyze verify --man=no "$unit"
  echo "systemd unit: systemd-analyze ok"
else
  echo "systemd-analyze or the fluxtuber user is missing, systemd unit not checked"
fi

# The helpers' units name programs that need not be on the build machine, so only their shape
# is checked here.
for unit in packaging/services/systemd/*.service; do
  for section in '[Unit]' '[Service]' '[Install]'; do
    grep -qxF "$section" "$unit" || { echo "$unit has no $section" >&2; exit 1; }
  done
  grep -q '^ExecStart=/' "$unit" || { echo "$unit has no ExecStart" >&2; exit 1; }
done
echo "systemd units: sections ok"

if command -v docker >/dev/null && docker compose version >/dev/null 2>&1; then
  docker compose -f packaging/container/compose.yaml config --quiet
  echo "compose.yaml: ok"
elif command -v podman-compose >/dev/null; then
  podman-compose -f packaging/container/compose.yaml config >/dev/null
  echo "compose.yaml: ok"
else
  echo "docker compose and podman-compose are missing, compose.yaml not checked"
fi
