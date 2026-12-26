#!/usr/bin/env bash
set -euo pipefail
sudo apt-get update -q
sudo apt-get install -yq --no-install-recommends \
  pkg-config libxkbcommon-dev libudev-dev libseat-dev libinput-dev libpixman-1-dev libdrm-dev libgbm-dev \
  dbus libegl1 libegl-mesa0 libgles2 libgl1-mesa-dri "$@"
rustup toolchain install
