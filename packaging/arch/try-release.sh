#!/bin/bash

set -euo pipefail
here=$(realpath "$0")
there=/srv/repository

usage() {
  echo "usage: packaging/arch/try-release.sh FOLDER"
  echo
  echo "Signs the packages in FOLDER with a key that is made for this trial, installs them in an empty"
  echo "Arch from that repository and from files, and wants everything refused that somebody changed."
  echo "Needs docker or podman. BACH_CONTAINER_ARGS holds more words for its \`run\`."
  exit 2
}

fails() {
  echo "try-release.sh: $1" >&2
  exit 1
}

says() {
  echo "try-release.sh: $1"
}

is_ready() {
  update-ca-trust
  { pacman-key --init && pacman-key --populate archlinux; } >/dev/null 2>&1
  pacman -Syu --noconfirm --needed git >/dev/null
}

is_released() {
  local commit version shot folder=/tmp/release
  version=$(pacman --query --info --file /packages/bach-[0-9]*-x86_64.pkg.tar.zst | sed -n 's/^Version *: \(.*\)-[0-9]*$/\1/p')
  mkdir "$folder"
  ln -s /packages/*.{tar.*,sha256} "$folder"
  gpg --batch --quiet --passphrase '' --quick-generate-key 'A trial <trial@example.invalid>' ed25519 sign never
  git config --global --add safe.directory /git
  git clone --quiet --bare /git /tmp/git
  export GIT_DIR=/tmp/git
  commit=$(bsdtar --extract --to-stdout --file "/packages/bach-$version.tar.gz" "bach-$version/commit")
  git update-ref -d "refs/tags/v$version"
  is_refused "there is no tag" /recipe/release.sh "$folder" trial@example.invalid
  git tag "v$version" "$commit~1"
  is_refused "and v$version is" /recipe/release.sh "$folder" trial@example.invalid
  git tag --force "v$version" "$commit" >/dev/null
  another_build "$folder"
  is_refused "comes from another build" /recipe/release.sh "$folder" trial@example.invalid
  rm "$folder"/bach-desktop-*
  ln -s /packages/bach-desktop-* "$folder"
  shot=$(ls "$folder"/bach-shot-*.tar.gz)
  rm "$shot"
  touch "$shot"
  is_refused "not as bach-shot.sh left them" /recipe/release.sh "$folder" trial@example.invalid
  ln --symbolic --force "/packages/${shot##*/}" "$shot"
  /recipe/release.sh "$folder" trial@example.invalid
  grep -q '^- ' "$folder/notes.md" || fails "the notes of the release are empty"
  mv "$folder/repository" /srv/good
}

another_build() {
  local built=$1/another
  mkdir "$built"
  bsdtar --extract --file "$1"/bach-desktop-*.pkg.tar.zst --directory "$built"
  sed -i 's/^builddate = .*/builddate = 1/' "$built/.PKGINFO"
  built=$(ls "$1"/bach-desktop-*.pkg.tar.zst)
  rm "$built"
  bsdtar --create --zstd --file "$built" --directory "$1/another" .PKGINFO usr
  rm -r "$1/another"
}

is_refused() {
  local why=$1
  shift
  if "$@" >/tmp/said 2>&1; then
    fails "went through: $*"
  fi
  grep -qiE "$why" /tmp/said || fails "$* does not say '$why':"$'\n'"$(</tmp/said)"
}

is_as_signed() {
  rm -rf "$there" /var/cache/pacman/pkg/bach* /var/lib/pacman/sync/bach.*
  cp --recursive /srv/good "$there"
}

is_changed() {
  local middle byte
  middle=$(($(stat --format %s "$1") / 2))
  byte=$(od --address-radix=n --format=u1 --skip-bytes="$middle" --read-bytes=1 "$1")
  printf "\\x$(printf %02x $((byte ^ 1)))" | dd of="$1" bs=1 seek="$middle" conv=notrunc status=none
}

trusts_the_key() {
  local whose
  whose=$(gpg --show-keys --with-colons "$there/bach.asc" | sed -n 's/^fpr:*\([0-9A-F]*\):$/\1/p' | head -n 1)
  pacman-key --add "$there/bach.asc" >/tmp/said 2>&1 || fails "the key is not taken:"$'\n'"$(</tmp/said)"
  pacman-key --lsign-key "$whose" >/tmp/said 2>&1 || fails "the key cannot be trusted:"$'\n'"$(</tmp/said)"
}

from_the_repository() {
  printf '\n[bach]\nSigLevel = Required TrustedOnly\nServer = file://%s\n' "$there" >>/etc/pacman.conf
  is_as_signed
  is_refused 'signature|key' pacman -Sy --noconfirm
  trusts_the_key
  pacman -Sy --noconfirm >/dev/null
  pacman -Sw --noconfirm bach-desktop >/dev/null
  says "the repository is taken once its key is trusted, and not before"

  is_as_signed
  is_changed "$there"/bach-desktop-*.pkg.tar.zst
  pacman -Sy --noconfirm >/dev/null
  is_refused 'invalid or corrupted' pacman -S --noconfirm bach-desktop
  is_as_signed
  rm "$there"/bach-desktop-*.sig
  pacman -Sy --noconfirm >/dev/null
  is_refused 'bach-desktop-.*\.sig|bach-desktop: missing required signature' pacman -S --noconfirm bach-desktop
  is_as_signed
  is_changed "$there/bach.db"
  is_refused 'invalid or corrupted' pacman -Sy --noconfirm
  is_as_signed
  rm "$there/bach.db.sig"
  is_refused "'bach\.db\.sig'" pacman -Sy --noconfirm
  ! pacman -Q bach bach-desktop 2>/dev/null || fails "something was installed"
  says "refused: a changed package, one without a signature, a changed list, and one without a signature"
}

from_files() {
  sed 's/^#* *LocalFileSigLevel.*/LocalFileSigLevel = Required/' /etc/pacman.conf >/tmp/for-bach.conf
  grep -q '^LocalFileSigLevel = Required$' /tmp/for-bach.conf || fails "pacman.conf has no LocalFileSigLevel"
  is_as_signed
  pacman -Sy --noconfirm >/dev/null
  is_changed "$there"/bach-desktop-*.pkg.tar.zst
  is_refused 'invalid or corrupted' takes_files
  is_as_signed
  rm "$there"/bach-desktop-*.sig
  is_refused 'missing required signature' takes_files
  is_as_signed
  takes_files >/dev/null
  pacman -Q bach bach-desktop >/dev/null
  says "from files: refused when changed or without a signature, and taken when whole"
}

takes_files() {
  pacman --config /tmp/for-bach.conf -U --noconfirm "$there"/bach-{,login-,shot-,desktop-}[0-9]*.pkg.tar.zst
}

case ${1:-} in
  --inside)
    is_ready
    is_released
    from_the_repository
    from_files
    ;;
  '' | -*) usage ;;
  *)
    [ $# -eq 1 ] || usage
    folder=$(realpath "$1")
    engine=$(command -v docker || command -v podman) || fails "neither docker nor podman is installed"
    history=$(realpath "$(git -C "${here%/*}" rev-parse --path-format=absolute --git-common-dir)")
    [ -e "$folder"/bach-*-libraries.tar.gz ] || (cd "${here%/*}/../.." && cargo xtask source --libraries "$folder")
    "$engine" run --rm --volume "$folder:/packages:ro" --volume "${here%/*}:/recipe:ro" --volume "$history:/git:ro" \
      ${BACH_CONTAINER_ARGS:-} docker.io/library/archlinux:base-devel bash /recipe/try-release.sh --inside
    ;;
esac
