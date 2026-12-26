#!/usr/bin/env bash
set -euo pipefail
scope="$1"
code="$2"
if [ "$scope" != success ]; then
  echo "what changed could not be read: $scope"
  exit 1
fi
case "$code" in
  true) want=success ;;
  false)
    want=skipped
    echo "documents only: the quick gate and WLCS are not run"
    ;;
  *)
    echo "what changed gave no answer: '$code'"
    exit 1
    ;;
esac
failed=0
for check in "Quick gate=$3" "WLCS=$4"; do
  if [ "${check#*=}" != "$want" ]; then
    echo "${check%%=*}: ${check#*=}"
    failed=1
  fi
done
exit "$failed"
