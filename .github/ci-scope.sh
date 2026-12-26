#!/usr/bin/env bash
set -euo pipefail
base="$1"
head="$2"
list=".github/documents-read-by-tests"
listed=()
while IFS= read -r line || [ -n "$line" ]; do
  listed+=("${line%$'\r'}")
done < "$list"
changed="$(mktemp)"
trap 'rm -f "$changed"' EXIT
git diff --name-only --no-renames -z "$base" "$head" > "$changed"
code=false
any=false
while IFS= read -r -d '' file; do
  any=true
  case "$file" in
    .claude/*) code=true ;;
    *.md)
      for name in "${listed[@]}"; do
        if [ "$file" = "$name" ]; then
          code=true
        fi
      done
      ;;
    *) code=true ;;
  esac
done < "$changed"
if [ "$any" = false ]; then
  code=true
fi
echo "code=$code"
