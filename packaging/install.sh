#!/bin/bash

set -euo pipefail
umask 022
crates=(bach-core bach-crab bach-guard bach-lock bach-logout bach-map bach-power bach-screenshot bach-settings bach-theme bach-wm bachctl)
list=/usr/share/bach/from-source

usage() {
  echo "usage: packaging/install.sh [--remove]"
  echo
  echo "Builds Bach and installs it with sudo, on a distribution without a package of Bach."
  echo "README.md says what it needs. --remove takes away what it installed."
  echo
  echo "For recipes of packages:"
  echo "  packaging/install.sh --build [WORDS FOR CARGO]"
  echo "  packaging/install.sh --into FOLDER arch|debian|fedora bach|bach-login|bach-desktop..."
  exit 2
}

fails() {
  echo "install.sh: $1" >&2
  exit 1
}

builds() {
  cargo build --release --target-dir target "$@" "${crates[@]/#/--package=}"
}

program() {
  install -Dm755 "${@/#/target/release/}" -t "$to/usr/bin"
}

file() {
  install -Dm644 "${@:2}" -t "$to/$1"
}

names_the_password_window() {
  [ "$system" = arch ] || sed -i 's|/usr/lib/mate-polkit/|/usr/libexec/|' "$1"
}

puts_bach() {
  program bach bach-crab bach-guard bach-lock bach-logout bach-power bach-screenshot bach-settings \
    bach-tablet bach-theme bach-wm bach-wm-autoname bach-xwayland-satellite bachctl
  install -Dm755 share/login/bach-login-start -t "$to/usr/bin"
  install -Dm755 target/release/libbach_map.so -t "$to/usr/lib/bach"
  file usr/share/bach/icons share/bach/icons/*
  file usr/share/bach/templates share/bach/templates/*
  names_the_password_window "$to/usr/share/bach/templates/wm.kdl"
  file usr/share/bach/themes share/bach/themes/*
  file usr/share/bach/waybar share/bach/waybar/widget.jsonc
  file usr/share/applications share/applications/bach-settings.desktop
  file usr/share/icons/hicolor/scalable/apps share/icons/hicolor/scalable/apps/bach-settings.svg
  file usr/share/wayland-sessions share/wayland-sessions/bach.desktop
  file usr/share/xdg-desktop-portal share/xdg-desktop-portal/bach-portals.conf
  file etc/xdg/xdg-desktop-portal-wlr share/xdg-desktop-portal-wlr/Bach
  file usr/lib/pam.d share/pam.d/bach-lock
  file etc/pam.d "share/pam.d/$system/bach-login"
}

puts_bach-login() {
  program bach-login
}

puts_bach-desktop() {
  local desktop=share/bach/desktop
  file etc/xdg/bach share/bach/templates/wm.kdl
  names_the_password_window "$to/etc/xdg/bach/wm.kdl"
  file usr/share/bach/desktop $desktop/{bar.css,bar.jsonc,fuzzel.ini,kitty.conf,mako.conf,wallpaper.jpg}
  file usr/share/bach/desktop/wallpapers $desktop/wallpapers/*
  install -Dm755 $desktop/{keys,own-kitty-conf,themed} -t "$to/usr/share/bach/desktop"
  file usr/share/glib-2.0/schemas share/glib-2.0/schemas/50_bach-desktop.gschema.override
  file usr/share/fonts/bach crates/bach-kit/font/Manrope-*.ttf
  install -Dm644 crates/bach-kit/font/OFL.txt "$to/usr/share/licenses/bach-desktop/MANROPE.txt"
  [ "$system" = debian ] || return 0
  local service
  for service in waybar mako; do
    install -d "$to/usr/lib/systemd/user/$service.service.d"
    printf '[Unit]\nConditionEnvironment=!XDG_CURRENT_DESKTOP=Bach\n' \
      >"$to/usr/lib/systemd/user/$service.service.d/bach.conf"
  done
}

this_system() {
  if [ -e /etc/pam.d/common-auth ]; then
    echo debian
  elif [ -e /etc/pam.d/postlogin ]; then
    echo fedora
  else
    fails "how this system checks passwords is not known; docs/install.md names the systems that are"
  fi
}

compiles_schemas() {
  local compiler
  compiler=$(PATH=$PATH:$(printf '%s:' /usr/lib/*/glib-2.0) command -v glib-compile-schemas) || return 0
  sudo "$compiler" /usr/share/glib-2.0/schemas
}

keeps_list() {
  sudo install -Dm644 "$1" "$list.new"
  sudo mv "$list.new" "$list"
}

installs() {
  [ "$(id -u)" -ne 0 ] || fails "run it as yourself; it asks for your password when it installs"
  ! command -v pacman >/dev/null || fails "Arch has packages of Bach; packaging/README.md says how to build them"
  command -v cargo >/dev/null || fails "cargo is missing; README.md says how to get it"
  system=$(this_system)
  cargo xtask satellite
  cargo install --locked --root target/bach-shot --tag "v$(<packaging/arch/bach-shot.version)" \
    --git https://github.com/bachwm/bach-shot
  builds --locked
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  to=$work/root
  puts_bach
  puts_bach-login
  puts_bach-desktop
  install -Dm755 target/bach-shot/bin/bach-shot -t "$to/usr/bin"
  find "$to" -type f -printf '/%P\n' >"$work/new"
  { cat "$list" 2>/dev/null || true; } >"$work/old"
  grep -vxFf "$work/old" "$work/new" >"$work/added" || true
  local path taken=()
  while read -r path; do
    [ ! -e "$path" ] && [ ! -L "$path" ] || taken+=("$path")
  done <"$work/added"
  [ ${#taken[@]} -eq 0 ] ||
    fails "these files are here already and are not from this script; move them away first:"$'\n'"$(printf '%s\n' "${taken[@]}")"
  sort -u "$work/old" "$work/new" >"$work/both"
  keeps_list "$work/both"
  sudo sh -c 'umask 022 && cp -r --remove-destination "$1/usr" "$1/etc" / && touch /usr/share/icons/hicolor' sh "$to"
  { grep -vxFf "$work/new" "$work/old" || true; } | sudo xargs -r -d '\n' rm -f
  keeps_list "$work/new"
  compiles_schemas
  echo
  echo 'Bach is installed. Log out and choose "Bach" at your login screen.'
}

removes() {
  [ -e "$list" ] || fails "nothing that it installed is here"
  [ -x /usr/bin/bachctl ] || fails "the last run broke off; run packaging/install.sh once more, then remove"
  sudo /usr/bin/bachctl may-go <"$list"
  sudo xargs -r -d '\n' rm -f <"$list"
  sudo rm -f "$list"
  sudo find /usr/share/bach /usr/lib/bach /usr/share/fonts/bach /usr/share/licenses/bach-desktop /etc/xdg/bach /usr/lib/systemd/user/{waybar,mako}.service.d \
    -type d -empty -delete 2>/dev/null || true
  compiles_schemas
  echo 'Bach is removed. Your own settings in ~/.config/bach are still there.'
}

cd "$(dirname "$(realpath "$0")")/.."
case ${1:-} in
  '') installs ;;
  --remove) removes ;;
  --build) builds "${@:2}" ;;
  --into)
    [ $# -ge 4 ] || usage
    to=$2 system=$3
    for part in "${@:4}"; do "puts_$part"; done
    ;;
  *) usage ;;
esac
