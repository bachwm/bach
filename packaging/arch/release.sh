#!/bin/bash

set -euo pipefail
shopt -s nullglob
names=(bach bach-login bach-desktop bach-debug)

usage() {
  echo "usage: packaging/arch/release.sh FOLDER KEY"
  echo
  echo "Signs the packages that packaging/arch/try.sh left in FOLDER with your key KEY, and lays"
  echo "out the repository for pacman in FOLDER/repository, with the source beside it. What the"
  echo "changelog says of the version goes to FOLDER/notes.md. The commit that the packages name has"
  echo "to be the one that the tag of their version has here."
  echo "Needs pacman and gpg. docs/release.md says what comes before and after."
  exit 2
}

fails() {
  echo "release.sh: $1" >&2
  exit 1
}

signs() {
  gpg --batch --yes --local-user "$key" --output "$1.sig" --detach-sign "$1"
}

told_by_the_package() {
  local program
  program=$(mktemp "$work/XXXXXX")
  bsdtar --extract --to-stdout --file "$1" usr/bin/bachctl >"$program"
  chmod +x "$program"
  "$program" --version | sed -n 's/^built from commit //p'
}

only_one() {
  [ $# -eq 1 ] || fails "$folder has to hold one $what, and holds $#"
  echo "$1"
}

commit_in() {
  bsdtar --extract --to-stdout --file "$1" "$2/commit"
}

told_of() {
  bsdtar --extract --to-stdout --file "$1" .PKGINFO | sed -n "s/^$2 = //p"
}

is_what_the_tag_says() {
  local tagged packed listed built
  tagged=$(git -C "$here" rev-parse --verify --quiet "refs/tags/v$version^{commit}") ||
    fails "there is no tag v$version"
  packed=$(commit_in "$source" "bach-$version") || fails "$source cannot be read"
  listed=$(commit_in "$libraries" "bach-$version-libraries") || fails "$libraries cannot be read"
  built=$(told_by_the_package "$bach")
  [ "$packed" = "$tagged" ] || fails "the source is of commit $packed, and v$version is $tagged"
  [ "$listed" = "$tagged" ] || fails "the libraries are of commit $listed, and v$version is $tagged"
  [ "$built" = "$tagged" ] || fails "the package is of commit $built, and v$version is $tagged"
}

notes() {
  git -C "$here" show "v$version:CHANGELOG.md" |
    awk -v heading="## $version" '/^## / { inside = $0 == heading; next } inside' | sed '/./,$!d'
}

lists() {
  repo-add --quiet --sign --key "$key" "$1/bach.db.tar.gz" "$1"/*.pkg.tar.zst
  local list
  for list in db files; do
    rm "$1/bach.$list" "$1/bach.$list.sig"
    mv "$1/bach.$list.tar.gz" "$1/bach.$list"
    mv "$1/bach.$list.tar.gz.sig" "$1/bach.$list.sig"
  done
}

[ $# -eq 2 ] || usage
folder=$(realpath "$1")
key=$2
here=$(dirname "$(realpath "$0")")
to=$folder/repository
[ ! -e "$to" ] || fails "$to is there already"
gpg --list-secret-keys "$key" >/dev/null 2>&1 || fails "gpg has no secret key $key"
work=$(mktemp --directory)
trap 'rm -rf "$work"' EXIT

what='package bach'
bach=$(only_one "$folder"/bach-[0-9]*-x86_64.pkg.tar.zst)
version=$(told_of "$bach" pkgver)
version=${version%-*}
release=$(basename "$bach" -x86_64.pkg.tar.zst)
release=${release#bach-}
what='source archive'
source=$(only_one "$folder/bach-$version.tar.gz")
libraries=$folder/bach-$version-libraries.tar.gz
[ -e "$libraries" ] || fails "run \`cargo xtask source --libraries\` first: $libraries is missing"
is_what_the_tag_says
notes >"$work/notes.md"
[ -s "$work/notes.md" ] || fails "CHANGELOG.md says nothing of $version"

mkdir "$work/repository"
for name in "${names[@]}"; do
  what="package $name of release $release"
  built=$(only_one "$folder/$name-$release"-*.pkg.tar.zst)
  [ "$(told_of "$built" builddate)" = "$(told_of "$bach" builddate)" ] ||
    fails "$built comes from another build than $bach"
  cp "$built" "$work/repository"
done
what='package bach-shot'
shot=$(only_one "$folder"/bach-shot-[0-9]*.pkg.tar.zst)
its_version=$(told_of "$shot" pkgver)
its_version=${its_version%-*}
its_source=$folder/bach-shot-$its_version.tar.gz
sums=$(cd "$folder" && sha256sum "${shot##*/}" "${its_source##*/}")
[ "$sums" = "$(<"$folder/bach-shot-$its_version.sha256")" ] ||
  fails "bach-shot $its_version and its source are not as bach-shot.sh left them"
cp "$shot" "$its_source" "$source" "$libraries" "$work/repository"
for file in "$work"/repository/*; do signs "$file"; done
lists "$work/repository"
gpg --armor --export "$key" >"$work/repository/bach.asc"
fingerprint=$(gpg --with-colons --fingerprint "$key" | sed -n 's/^fpr:*\([0-9A-F]*\):$/\1/p' | head -n 1)
printf '\nThe key `bach.asc` has the fingerprint `%s`.\n' "$fingerprint" >>"$work/notes.md"
cp "$work/notes.md" "$folder/notes.md"
cp --recursive "$work/repository" "$to"
echo "release.sh: $to holds Bach $version, signed with $fingerprint"
