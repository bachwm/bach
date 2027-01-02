#!/bin/bash

set -euo pipefail

usage() {
  echo "usage: packaging/arch/bach-shot.sh FOLDER [VERSION]"
  echo
  echo "Builds the package of bach-shot by its own recipe and leaves it in FOLDER, with an archive of"
  echo "its source and the libraries in it, and the checksums of both, which release.sh compares."
  echo "Without VERSION it takes the one in bach-shot.version."
  echo "Needs cargo and the tools of makepkg, and asks for your password to install what the recipe needs."
  exit 2
}

[ $# -eq 1 ] || [ $# -eq 2 ] || usage
folder=$(realpath "$1")
version=${2:-$(<"$(dirname "$(realpath "$0")")/bach-shot.version")}
named=bach-shot-$version
work=$(mktemp --directory)
trap 'rm -rf "$work"' EXIT
git clone --quiet --config advice.detachedHead=false --depth 1 --branch "v$version" \
  https://github.com/bachwm/bach-shot "$work/$named"
cd "$work/$named"
cargo vendor --quiet --locked vendor >/dev/null
tar --create --gzip --file "$folder/$named.tar.gz" --exclude-vcs --directory "$work" "$named"
cd packaging/arch
PKGDEST=$folder SRCDEST=$work makepkg --syncdeps --rmdeps --noconfirm
cd "$folder"
sha256sum "$named"-*.pkg.tar.zst "$named.tar.gz" >"$named.sha256"
