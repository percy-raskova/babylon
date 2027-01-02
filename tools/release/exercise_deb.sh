#!/usr/bin/env bash
# Install the Debian package on a clean Debian 13, play it as an ordinary user, and remove it.
# Runs as root in a throwaway container that shares the host's Docker socket and /usr/lib/babylon.

set -euo pipefail

readonly PACKAGE="$1"
VERSION="$(dpkg-deb --field "$PACKAGE" Version)"
readonly VERSION

# The image has no sudo; the bounded apt helper asks for it.
printf '#!/bin/sh\nshift\nexec "$@"\n' > /usr/local/bin/sudo
chmod +x /usr/local/bin/sudo
# apt brings the package's dependencies: nothing else is installed by hand.
/install-packages "$PACKAGE"
if ldd /usr/lib/babylon/bin/* | grep "not found"; then exit 1; fi

useradd --create-home player
play() { runuser --user player -- env HOME=/home/player babylon "$@"; }

# Without Docker access the game says what to run, and the package has changed no account.
if play --smoke > /tmp/refused 2>&1; then
  echo "the game started without Docker access" >&2
  exit 1
fi
cat /tmp/refused
# shellcheck disable=SC2016 # the player's shell expands $USER, not this one
grep -F 'sudo usermod -aG docker "$USER"' /tmp/refused

# The container's docker group has the number that the host's socket carries.
groupmod --non-unique --gid "$(stat --format=%g /var/run/docker.sock)" docker
usermod -aG docker player
# First prove New, a committed period, restart and Open with no model files.
# The database comes out of the package. The runner holds no copy.
test -z "$(docker image ls --quiet babylon-postgres)"
BABYLON_NO_MODELS=1 BABYLON_OFFLINE=1 play --smoke --preset standard
test ! -e /home/player/.local/share/babylon/models
test -n "$(docker image ls --quiet babylon-postgres)"
# Then require actual City PD odds in a separate national campaign.
play --smoke --preset national-world --decision-model
test -f /home/player/.local/share/babylon/mods/README.md
# Playing wrote nothing under the installed files.
# (The slim image drops documentation folders, so dpkg reports those files as missing.)
if dpkg --verify babylon | grep -v " /usr/share/doc/"; then exit 1; fi
test -z "$(find /usr/lib/babylon -newer /tmp/refused)"

project="babylon-preview-v2-$(id -u player)-${VERSION//./-}"
test -n "$(docker ps --quiet --filter "label=com.docker.compose.project=$project")"
apt-get remove --yes babylon
test -z "$(docker ps --all --quiet --filter "label=com.docker.compose.project=$project")"
test -z "$(docker image ls --quiet babylon-postgres)"
# Removing the game keeps its saves; the guide says how to delete them.
docker volume rm "${project}_saves"
test ! -e /usr/bin/babylon
test -z "$(ls --almost-all /usr/lib/babylon)"
