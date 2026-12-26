#!/usr/bin/env bash
set -u
if [ $# -ne 3 ]; then
  echo "usage: scripts/portal-chooser.sh SETTINGS-FOLDER BACHCTL CHOOSER-FILE"
  exit 2
fi
folder="$1/xdg-desktop-portal-wlr"
chooser="$folder/Bach"
general="$folder/config"
written="# written by Bach's hands-on.sh"
ours="$(cat "$3")" || exit 1
named="=bachctl "
case "$ours" in *"$named"*) ;; *) echo "$3 names no bachctl"; exit 1 ;; esac
quoted="'$(printf '%s' "$2" | sed "s/'/'\\\\''/g")'"

mine=0
if [ -e "$chooser" ] || [ -L "$chooser" ]; then
  if ! grep -qxF "$written" "$chooser" 2>/dev/null; then
    echo "leaving $chooser as it is; what to share is picked as it says"
    exit 0
  fi
  mine=1
fi
if [ -e "$general" ] || [ -L "$general" ]; then
  if [ "$mine" = 1 ]; then
    rm -f "$chooser" || exit 1
    echo "took $chooser away, because $general is there"
  fi
  if grep -Eq '^[[:space:]]*chooser_(type|cmd)[[:space:]]*=' "$general"; then
    echo "leaving $general as it is; what to share is picked as it says"
  else
    echo "leaving $general as it is; to pick windows with the mouse, add under [screencast] there:"
    echo "  chooser_type=dmenu"
    echo "  chooser_cmd=$quoted choose"
  fi
  exit 0
fi

fresh=""
if mkdir -p "$folder" && fresh="$(mktemp "$folder/.Bach.XXXXXX")" &&
  printf '%s\n%s=%s %s\n' "$written" "${ours%%"$named"*}" "$quoted" "${ours#*"$named"}" >"$fresh" &&
  chmod 644 "$fresh" && mv -fT "$fresh" "$chooser"; then
  exit 0
fi
[ -n "$fresh" ] && rm -f "$fresh"
echo "could not write $chooser; windows to share are picked from a list"
exit 1
