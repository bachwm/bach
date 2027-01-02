#!/bin/bash

set -euo pipefail

usage() {
  echo "usage: packaging/arch/update.sh"
  echo
  echo "Builds the commit that is checked out and updates the packages of Bach that this Arch has."
  echo "The packages lie in ~/.cache/bach-packages/now afterwards, and those from the update before"
  echo "in ~/.cache/bach-packages/previous. Needs rustup."
  exit 2
}

fails() {
  echo "update.sh: $1" >&2
  exit 1
}

[ $# -eq 0 ] || usage
here=$(dirname "$(realpath "$0")")
folder=${XDG_CACHE_HOME:-$HOME/.cache}/bach-packages
mapfile -t names < <(pacman --query --quiet bach bach-login bach-desktop bach-debug 2>/dev/null)
[ ${#names[@]} -gt 0 ] || fails "no package of Bach is installed; packaging/README.md says how to begin"

rm -rf "$folder/building"
mkdir -p "$folder/building"
(cd "$here" && cargo xtask source "$folder/building")
git -C "$here" archive HEAD PKGBUILD '*.install' | tar -x -C "$folder/building"
if [[ " ${names[*]} " = *' bach-desktop '* ]] &&
  ! pacman --deptest "bach-shot>=$(<"$here/bach-shot.version")" >/dev/null; then
  "$here/bach-shot.sh" "$folder/building"
  names+=(bach-shot)
fi
cd "$folder/building"
sed -i "s/^pkgrel=.*/pkgrel=$(date +%Y%m%d%H%M)/" PKGBUILD
makepkg --syncdeps
files=()
for name in "${names[@]}"; do files+=("$name"-[0-9]*.pkg.tar.zst); done
sudo pacman -U "${files[@]}"
rm -rf src pkg
cd "$folder"
rm -rf previous
[ ! -e now ] || mv now previous
mv building now
echo "update.sh: $(pacman --query bach) counts from your next login"
