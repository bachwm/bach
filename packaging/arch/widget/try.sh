#!/bin/bash

set -euo pipefail
here=$(realpath "$0")
widget=/usr/share/bach/waybar/widget.jsonc
own=/tmp/own

usage() {
  echo "usage: packaging/arch/widget/try.sh FOLDER"
  echo
  echo "Shows Bach's widget in the Waybar of Arch, from the package in FOLDER: in a bar with other"
  echo "modules, with each setting and with values that make no sense. The pictures are left in"
  echo "FOLDER/widget. Needs docker or podman. BACH_CONTAINER_ARGS holds more words for its \`run\`."
  exit 2
}

fails() {
  echo "widget/try.sh: $1" >&2
  exit 1
}

is_ready() {
  update-ca-trust
  [ -s /etc/pacman.d/gnupg/pubring.gpg ] || { pacman-key --init && pacman-key --populate archlinux; } >/dev/null 2>&1
  pacman -Syu --noconfirm --needed waybar sway grim imagemagick jq ttf-dejavu >/dev/null 2>&1
  [ -e "$widget" ] || pacman -U --noconfirm /packages/bach-[0-9]*.pkg.tar.zst >/dev/null
  setcap -r /usr/bin/sway
  mkdir -p "$own/bin" /packages/widget
  install -m755 /recipe/bach-wm "$own/bin"
  echo '{ "custom/first": { "format": "one" } }' >"$own/first.jsonc"
  echo '* { font-family: "DejaVu Sans"; font-size: 14px; border: none; min-height: 0; }
    window#waybar { background: #101820; color: #ffffff; }
    #custom-first { background: #ff0000; min-width: 60px; }
    #custom-last { background: #00ff00; min-width: 60px; }' >"$own/style.css"
}

shows() {
  local settings=$2 folder="$own/$1"
  mkdir -m700 "$folder"
  jq --null-input --argjson settings "$settings" --arg widget "$widget" --arg own "$own" '{
    include: [$own + "/first.jsonc", $widget], height: 40,
    "modules-left": ["custom/first", "cffi/bach-workspaces"], "modules-right": ["custom/last"],
    "custom/last": { format: "two" }
  } + if $settings == {} then {} else { "cffi/bach-workspaces": $settings } end' >"$folder/bar.json"
  cat >"$folder/sway" <<END
output HEADLESS-1 resolution 1280x720 position 0 0 scale 1
exec sh -c 'PATH=$own/bin:\$PATH exec waybar -c $folder/bar.json -s $own/style.css >$folder/log 2>&1'
END
  XDG_RUNTIME_DIR=$folder WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    LIBSEAT_BACKEND=noop dbus-run-session sway --config "$folder/sway" >"$folder/sway.log" 2>&1 &
  local sway=$! picture="$folder/bar.png" before='' now settled=''
  for _ in {1..60}; do
    sleep 0.5
    XDG_RUNTIME_DIR=$folder WAYLAND_DISPLAY=wayland-1 grim -g '0,0 1280x60' "$picture" 2>/dev/null || continue
    now=$(identify -format '%# %k' "$picture")
    if [ "$now" = "$before" ] && [ "${now##* }" -ge 20 ]; then
      settled=yes
      break
    fi
    before=$now
  done
  kill "$sway"
  wait "$sway" || true
  [ "$settled" ] || fails "$1: no picture of the bar came to rest within 30 seconds"
  cp "$picture" "/packages/widget/$1.png"
  has "$1" 5 20 '#FF0000'
  has "$1" 1275 20 '#00FF00'
}

has() {
  local found
  found=$(magick "/packages/widget/$1.png" -format "%[hex:p{$2,$3}]" info:)
  [ "#${found:0:6}" = "$4" ] || fails "$1: at $2,$3 is #$found and not $4"
}

is_like() {
  magick compare -metric AE "/packages/widget/$1.png" "/packages/widget/$2.png" null: >/dev/null 2>&1
}

shows_all() {
  is_ready
  shows usual '{}'
  shows written '{ "radius": 8, "spacing": 6, "icon-size": 16, "height": 30, "edge": 1.5, "separator": "" }'
  is_like usual written || fails "the usual values written down look different"
  local one
  for one in radius:0 spacing:20 icon-size:22 height:20 edge:4; do
    shows "${one%:*}" "{ \"${one%:*}\": ${one#*:} }"
    ! is_like usual "${one%:*}" || fails "${one%:*} changes nothing"
  done
  shows separator '{ "separator": ":" }'
  ! is_like usual separator || fails "separator changes nothing"
  shows low-and-thick '{ "height": 16, "edge": 8 }'
  shows senseless '{ "radius": -4, "spacing": "wide", "icon-size": 1000, "height": [1], "edge": null, "separator": "and" }'
  is_like usual senseless || fails "values without sense change the bar"
  for one in radius spacing icon-size height edge; do
    grep -q "bach-map: \`$one\` is a number from" "$own/senseless/log" || fails "the log does not name $one"
  done
  grep -q 'bach-map: `separator` is one character' "$own/senseless/log" || fails "the log does not name separator"
  [ "$(grep -c 'bach-map: ' "$own/usual/log")" = 0 ] || fails "the log names a setting that nobody wrote"
}

case ${1:-} in
  --shows) shows_all ;;
  '' | -*) usage ;;
  *)
    [ $# -eq 1 ] || usage
    folder=$(realpath "$1")
    engine=$(command -v docker || command -v podman) || fails "neither docker nor podman is installed"
    "$engine" run --rm --volume "$folder:/packages" --volume "${here%/*}:/recipe:ro" \
      ${BACH_CONTAINER_ARGS:-} docker.io/library/archlinux:base bash /recipe/try.sh --shows
    echo "widget/try.sh: the widget fits in; the pictures are in $folder/widget"
    ;;
esac
