#!/usr/bin/env bash
# Run one command on a private virtual X display (Xvfb), then stop the display.
#
# Usage:   tools/run_on_virtual_display.sh [options] [--] COMMAND [ARGS...]
#          (or: mise run xvfb:run -- COMMAND [ARGS...])
#
# Options:
#   --size WxHxD          screen size and depth (default 1920x1080x24)
#   --display-file PATH   write the display name (for example :99) to PATH once
#                         the display is ready, so another shell can drive it
#
# The command sees an environment that keeps every window and sound off the
# desktop:
#   DISPLAY               the new virtual display
#   WAYLAND_DISPLAY       unset, so winit cannot pick the desktop's Wayland
#                         session over the virtual X display
#   VK_DRIVER_FILES       lavapipe (CPU Vulkan); a GPU driver cannot present to
#   VK_ICD_FILENAMES      Xvfb. Set BABYLON_VDISPLAY_GPU=1 to keep the host's
#                         Vulkan drivers instead.
#   ALSA_CONFIG_PATH      a config whose default sound device is ALSA's null
#                         sink. Set BABYLON_VDISPLAY_AUDIO=1 to keep host sound.
#
# Install the packages first: mise run xvfb:install
# The display is stopped when the command exits; the script exits with the
# command's status.
set -euo pipefail

size="1920x1080x24"
display_file=""

usage() {
  sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
}

while (($# > 0)); do
  case "$1" in
    --size)
      size="${2:?--size needs WxHxD}"
      shift 2
      ;;
    --display-file)
      display_file="${2:?--display-file needs a path}"
      shift 2
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    --)
      shift
      break
      ;;
    -*)
      echo "run_on_virtual_display: unknown option: $1 (try --help)" >&2
      exit 2
      ;;
    *) break ;;
  esac
done

if (($# == 0)); then
  echo "run_on_virtual_display: no command given (try --help)" >&2
  exit 2
fi
if [[ ! "$size" =~ ^[1-9][0-9]*x[1-9][0-9]*x(8|16|24|32)$ ]]; then
  echo "run_on_virtual_display: --size must look like 1920x1080x24" >&2
  exit 2
fi
if ! command -v Xvfb >/dev/null 2>&1; then
  echo "run_on_virtual_display: Xvfb is not installed; run: mise run xvfb:install" >&2
  exit 127
fi

work_dir="$(mktemp -d "${TMPDIR:-/tmp}/babylon-vdisplay.XXXXXX")"
xvfb_pid=""
display_file_written=0

# shellcheck disable=SC2329  # invoked by the EXIT trap
cleanup() {
  if [[ -n "$xvfb_pid" ]] && kill -0 "$xvfb_pid" 2>/dev/null; then
    kill "$xvfb_pid" 2>/dev/null || true
    wait "$xvfb_pid" 2>/dev/null || true
  fi
  if ((display_file_written)); then
    rm -f "$display_file"
  fi
  rm -rf "$work_dir"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# -displayfd lets Xvfb choose a free display number and report it once it
# accepts connections, so parallel runs never race for the same number.
# -nolisten tcp keeps the display on this machine's local socket only.
Xvfb -displayfd 3 -screen 0 "$size" -nolisten tcp -noreset \
  3>"$work_dir/display" 2>"$work_dir/xvfb.log" &
xvfb_pid=$!

display_number=""
for _ in $(seq 1 100); do
  display_number="$(tr -dc '0-9' <"$work_dir/display")"
  if [[ -n "$display_number" ]]; then
    break
  fi
  if ! kill -0 "$xvfb_pid" 2>/dev/null; then
    break
  fi
  sleep 0.1
done
if [[ -z "$display_number" ]]; then
  echo "run_on_virtual_display: Xvfb did not start; its log follows" >&2
  cat "$work_dir/xvfb.log" >&2
  exit 1
fi

export DISPLAY=":$display_number"
unset WAYLAND_DISPLAY
export XDG_SESSION_TYPE=x11

if [[ "${BABYLON_VDISPLAY_GPU:-0}" != "1" ]]; then
  lavapipe_icd=""
  for candidate in /usr/share/vulkan/icd.d/lvp_icd*.json; do
    if [[ -f "$candidate" ]]; then
      lavapipe_icd="$candidate"
      break
    fi
  done
  if [[ -z "$lavapipe_icd" ]]; then
    echo "run_on_virtual_display: lavapipe is missing; run: mise run xvfb:install" >&2
    exit 1
  fi
  export VK_DRIVER_FILES="$lavapipe_icd"
  export VK_ICD_FILENAMES="$lavapipe_icd"
fi

if [[ "${BABYLON_VDISPLAY_AUDIO:-0}" != "1" ]]; then
  # Replaces the host's whole ALSA configuration for this command only, so no
  # PulseAudio or PipeWire route is loaded and playback goes nowhere.
  cat >"$work_dir/asound.conf" <<'EOF'
pcm.!default { type null }
ctl.!default { type hw card 0 }
EOF
  export ALSA_CONFIG_PATH="$work_dir/asound.conf"
fi

if [[ -n "$display_file" ]]; then
  printf '%s\n' "$DISPLAY" >"$display_file"
  display_file_written=1
fi
echo "run_on_virtual_display: DISPLAY=$DISPLAY ($size) ready" >&2

status=0
"$@" || status=$?
exit "$status"
