#!/bin/bash

until [ -e "$1" ]; do sleep 0.2; done
exec 3<>"$1"
while IFS= read -r line <&3; do
  said=$(bash -c "$(base64 -d <<<"$line")" 2>&1 </dev/null)
  code=$?
  printf '%s %s\n' "$code" "$(base64 -w0 <<<"$said")" >&3
done
