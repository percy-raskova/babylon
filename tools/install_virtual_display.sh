#!/usr/bin/env bash
# Install the packages that let the Bevy client run on a virtual X display
# (Xvfb), so a person or an agent can open the real client, hover, click and
# take screenshots without the window appearing on the desktop.
#
# Usage:   tools/install_virtual_display.sh          (or: mise run xvfb:install)
#          tools/install_virtual_display.sh --check  (or: mise run xvfb:check)
#
# --check installs nothing and needs no sudo: it lists the missing packages and
# exits 1 when any are missing. Without --check the script installs only the
# missing packages with apt-get. It targets Debian and Ubuntu, the hosts
# SETUP_GUIDE.md supports; elsewhere it prints the package list and exits 2.
#
# The package list is the single source of truth for this feature; the
# reference page docs/reference/virtual-display.rst explains each entry.
set -euo pipefail

readonly PACKAGES=(
  xvfb                # the virtual X server
  mesa-vulkan-drivers # lavapipe, the CPU Vulkan driver wgpu renders with
  libvulkan1          # the Vulkan loader
  libxkbcommon-x11-0  # keyboard map for X11 windows; winit panics without it
  xdotool             # move the pointer, click, type, find the window
  scrot               # screenshot of the virtual screen
  x11-utils           # xwininfo / xdpyinfo, to inspect windows and the screen
)

check_only=0
case "${1:-}" in
  "") ;;
  --check) check_only=1 ;;
  -h | --help)
    sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
    exit 0
    ;;
  *)
    echo "install_virtual_display: unknown argument: $1 (try --help)" >&2
    exit 2
    ;;
esac

if ! command -v dpkg-query >/dev/null 2>&1 || ! command -v apt-get >/dev/null 2>&1; then
  echo "install_virtual_display: this host has no dpkg/apt-get. Install these" >&2
  echo "packages (or your distribution's equivalents) by hand: ${PACKAGES[*]}" >&2
  exit 2
fi

missing=()
for package in "${PACKAGES[@]}"; do
  status="$(dpkg-query -W -f='${db:Status-Status}' "$package" 2>/dev/null || true)"
  if [[ "$status" != "installed" ]]; then
    missing+=("$package")
  fi
done

if ((${#missing[@]} == 0)); then
  echo "install_virtual_display: all ${#PACKAGES[@]} packages installed"
  exit 0
fi

if ((check_only)); then
  echo "install_virtual_display: missing: ${missing[*]}" >&2
  echo "install_virtual_display: install them with: mise run xvfb:install" >&2
  exit 1
fi

echo "install_virtual_display: installing: ${missing[*]}"
sudo env DEBIAN_FRONTEND=noninteractive apt-get update
sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "${missing[@]}"
echo "install_virtual_display: done"
