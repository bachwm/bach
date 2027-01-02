#!/bin/bash

set -euo pipefail
here=$(realpath "$0")
window_only='^lib(X11|X11-xcb|Xfixes|Xi|xkbcommon-x11)\.so'
unversioned='^lib[^ ]*\.so$'
only_installed='Split PKGBUILD needs additional makedepends'
packages=(bach bach-login bach-shot bach-desktop)

usage() {
  echo "usage: packaging/arch/try.sh FOLDER"
  echo
  echo "Builds Bach's packages from the last commit in an empty Arch, checks them there, installs them"
  echo "on another empty Arch and removes them again. The packages are left in FOLDER."
  echo "Needs docker or podman. BACH_CONTAINER_ARGS holds more words for its \`run\`."
  exit 2
}

fails() {
  echo "try.sh: $1" >&2
  exit 1
}

is_ready() {
  update-ca-trust
  [ -s /etc/pacman.d/gnupg/pubring.gpg ] || { pacman-key --init && pacman-key --populate archlinux; } >/dev/null 2>&1
  pacman -Syu --noconfirm --needed "$@" >/dev/null
}

says_nothing() {
  local said
  said=$(cat)
  [ -z "$said" ] || fails "$1:"$'\n'"$said"
}

owners() {
  pacman -Qqo "$@" | sort -u
}

builds() {
  is_ready namcap
  useradd --create-home builder
  echo 'builder ALL=(ALL) NOPASSWD: ALL' >/etc/sudoers.d/builder
  chmod 440 /etc/sudoers.d/builder
  install -d -o builder /build
  cp /packages/bach-[0-9]*.tar.gz /recipe/PKGBUILD /recipe/bach*.install /build
  chown builder /build/*
  cd /build
  local variable kept=()
  for variable in https_proxy HTTPS_PROXY no_proxy NO_PROXY; do
    [ -z "${!variable:-}" ] || kept+=("$variable=${!variable}")
  done
  echo 'Defaults env_keep += "https_proxy HTTPS_PROXY no_proxy NO_PROXY"' >>/etc/sudoers.d/builder
  sudo -u builder env "${kept[@]}" makepkg --syncdeps --noconfirm
  sudo -u builder env "${kept[@]}" /recipe/bach-shot.sh /build
  install -m644 -t /packages ./*.pkg.tar.zst ./bach-shot-*.{tar.gz,sha256}
  local name built
  for name in "${packages[@]}"; do
    built=$(file_of "$name")
    is_clean "$name" "$built"
    is_whole "$name"
    [ "$name" = bach-desktop ] || needs_what_it_says "$name" "$built"
  done
}

file_of() {
  ls "/packages/$1"-[0-9]*.pkg.tar.zst
}

dependencies() {
  pacman --query --info --file "$1" | sed -n 's/^Depends On *: //p' | tr -s ' ' '\n' | grep -vE '^bach(-login=|-shot$|=)'
}

is_clean() {
  local folder=/tmp/unpacked/$1
  mkdir -p "$folder"
  tar --extract --file "$2" --directory "$folder"
  local found
  found=$(namcap /build/PKGBUILD "$2") || fails "namcap itself failed"
  { grep ' E: ' <<<"$found" | grep -vF "$only_installed" || true; } | says_nothing "namcap finds errors"
  { grep -rlaE '/build/src|/home/[a-z]' "$folder"/[eu]* || true; } |
    says_nothing "paths of the machine that built it are in"
}

is_whole() {
  local licences=/tmp/unpacked/$1/usr/share/licenses/$1 text
  if [ "$1" = bach-desktop ]; then
    grep -q 'SIL OPEN FONT LICENSE' "$licences/MANROPE.txt" || fails "the licence of the font is missing"
    return
  fi
  [ "$1" != bach ] || [ -s "$licences/ICONS.md" ] || fails "the licences lack ICONS.md"
  local texts=(BUILT-IN.txt RUST.html)
  [ "$1" = bach-shot ] || texts+=(LICENSE LICENSE-MIT)
  for text in "${texts[@]}"; do
    [ -s "$licences/$text" ] || fails "the licences lack $text"
  done
  [ "$1" != bach-shot ] || return 0
  for text in smithay libseat xcb-util-cursor 'the font Manrope' 'Mozilla Public License'; do
    grep -q "$text" "$licences/BUILT-IN.txt" || fails "BUILT-IN.txt says nothing of $text"
  done
}

needs_what_it_says() {
  local loads says dependency files=()
  mapfile -t files < <(find "/tmp/unpacked/$1/usr/bin" "/tmp/unpacked/$1/usr/lib" -type f 2>/dev/null)
  loads=$(
    {
      grep -hoaE 'lib[A-Za-z0-9_+-]+\.so(\.[0-9]+)?' "${files[@]}" |
        grep -vE "$window_only|$unversioned" | sort -u |
        while read -r library; do owners "/usr/lib/$library"; done
      case $1 in
        bach) owners /bin/sh ;;
        bach-login) echo greetd ;;
      esac
    } | sort -u
  )
  says=$(
    dependencies "$2" |
      while read -r dependency; do
        pacman -Qq "${dependency%%=*}"
      done | sort -u
  )
  diff <(echo "$says") <(echo "$loads") | says_nothing "$1: declared (<) and loaded (>) differ"
}

everything() {
  find / -xdev \( -path /proc -o -path /sys -o -path /run -o -path /tmp -o -path /packages -o -path /recipe \
    -o -path /var/lib/pacman -o -path /var/cache -o -path /var/log -o -path /etc/ld.so.cache \
    -o -path '/usr/share/applications/*.cache' -o -path '*/hicolor/icon-theme.cache' \
    -o -path '*/schemas/gschemas.compiled' \) -prune \
    -o \( -type d -printf '%p/\t%m %U:%G\n' \) -o \( -type l -printf '%p\t-> %l\n' \) \
    -o -printf '%p\t%y %m %U:%G %s %T@\n' | sort
}

must_hold() {
  local archive
  cat "/recipe/$1.files"
  [ "$1" = bach ] || return 0
  archive=$(ls /packages/bach-[0-9]*.tar.gz)
  tar --list --file "$archive" | sed -n 's,^[^/]*/share/bach/\(icons\|templates\|themes\)/.*[^/]$,/&,p' |
    sed 's,^/[^/]*/share,/usr/share,'
}

installs() {
  is_ready diffutils
  local version commit name before after untouched
  version=$(pacman --query --info --file "$(file_of bach)" | sed -n 's/^Version *: \(.*\)-[0-9]*$/\1/p')
  commit=$(tar --extract --to-stdout --file /packages/bach-[0-9]*.tar.gz "bach-$version/commit")
  needs_first bach
  pacman -U --noconfirm "$(file_of bach)" >/dev/null
  the_doctor_looks
  grep -q 'no terminal can open' /tmp/doctor || fails "with bach alone the doctor misses no terminal"
  pacman -R --noconfirm bach >/dev/null
  needs_first bach-login bach-shot bach-desktop
  untouched=$(everything)
  for name in "${packages[@]}"; do
    before=$(everything)
    pacman -U --noconfirm "$(file_of "$name")" >/dev/null
    after=$(everything)
    { diff <(echo "$before") <(echo "$after") | grep '^<' || true; } | says_nothing "installing $name changed"
    diff <(must_hold "$name" | sort) \
      <(diff <(echo "$before") <(echo "$after") | sed -n 's/^> \([^\t]*[^/\t]\)\t.*/\1/p' | sort) |
      says_nothing "$name: what must be there (<) and what came (>) differ"
    says_its_version "$name"
  done
  the_doctor_looks
  { grep '^  problem' /tmp/doctor | grep -vE 'no graphics card|PipeWire is installed but does not run' || true; } |
    says_nothing "the doctor finds"
  the_terminal_is_the_persons
  [ ! -e /etc/systemd/system/display-manager.service ] || fails "a login was turned on"
  pacman -R --noconfirm bach-desktop >/dev/null
  [ ! -e /etc/xdg/bach ] || fails "removing bach-desktop leaves its settings"
  pacman -R --noconfirm bach-login bach-shot bach >/dev/null
  diff <(echo "$untouched") <(everything) | says_nothing "removing leaves or takes"
}

says_its_version() {
  local program
  for program in $(pacman -Qql "$1" | grep -E '^/usr/(bin|lib/bach)/.'); do
    [ "${program##*/}" != bach-login-start ] || continue
    { ldd "$program" | grep 'not found' || true; } | says_nothing "$program lacks"
    case $program in
      *.so | */bach-xwayland-satellite | */bach-shot) continue ;;
    esac
    "$program" --version >/tmp/said || fails "$program --version fails"
    diff /tmp/said <(printf '%s %s\nbuilt from commit %s\n' "${program##*/}" "$version" "$commit") |
      says_nothing "$program does not say (>) its version"
  done
}

needs_first() {
  local name
  for name in "$@"; do dependencies "$(file_of "$name")"; done | sort -u |
    xargs pacman -S --noconfirm --needed --asdeps >/dev/null
}

the_doctor_looks() {
  local code=0
  bachctl doctor --all >/tmp/doctor || code=$?
  { [ "$code" -le 1 ] && tail -n 1 /tmp/doctor | grep -qE '^[0-9]+ problems?, '; } ||
    fails "the doctor ended with $code:"$'\n'"$(</tmp/doctor)"
}

the_terminal_is_the_persons() {
  local sizes said
  mkdir -p /tmp/{home/.config,settings,named,everybody,empty}/kitty
  echo 'font_size 21' >/tmp/home/.config/kitty/kitty.conf
  echo 'font_size 22' >/tmp/settings/kitty/kitty.conf
  echo 'font_size 23' >/tmp/named/kitty/kitty.conf
  echo 'font_size 24' >/tmp/everybody/kitty/kitty.conf
  said=$(
    font_of HOME=/tmp/nothing
    font_of HOME=/tmp/home
    font_of HOME=/tmp/home XDG_CONFIG_HOME=/tmp/settings
    font_of HOME=/tmp/home XDG_CONFIG_HOME=/tmp/settings KITTY_CONFIG_DIRECTORY=/tmp/named/kitty
    font_of HOME=/tmp/nothing XDG_CONFIG_DIRS=/tmp/nowhere:/tmp/everybody
    font_of HOME=/tmp/home KITTY_CONFIG_DIRECTORY=/tmp/empty/kitty
  )
  sizes=$'11.5\n21.0\n22.0\n23.0\n24.0\n11.5'
  [ "$said" = "$sizes" ] || fails "kitty takes other settings than the person's own:"$'\n'"$said"
}

font_of() {
  env "$@" kitty +runpy 'from kitty.config import load_config
print(load_config("/usr/share/bach/desktop/kitty.conf").font_size)'
}

in_an_empty_arch() {
  local engine
  engine=$(command -v docker || command -v podman) || fails "neither docker nor podman is installed"
  "$engine" run --rm --volume "$folder:/packages" --volume "${here%/*}:/recipe:ro" \
    ${BACH_CONTAINER_ARGS:-} "docker.io/library/archlinux:$1" bash /recipe/try.sh "$2"
}

case ${1:-} in
  --builds) builds ;;
  --installs) installs ;;
  '' | -*) usage ;;
  *)
    [ $# -eq 1 ] || usage
    mkdir -p "$1"
    folder=$(realpath "$1")
    { ls "$folder"/bach-* 2>/dev/null || true; } | says_nothing "there are packages already"
    (cd "${here%/*}/../.." && cargo xtask source "$folder")
    in_an_empty_arch base-devel --builds
    in_an_empty_arch base --installs
    echo "try.sh: built, installed and removed; the packages are in $folder"
    ;;
esac
