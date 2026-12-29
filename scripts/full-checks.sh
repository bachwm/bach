#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
to="target/full-checks/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$to"
failed=0

try() {
  local name="$1" started=$SECONDS end=passed
  shift
  echo "$name: running, $to/$name.log"
  if ! "$@" 2>&1 | cat > "$to/$name.log"; then
    end=FAILED
    failed=1
  fi
  echo "$name: $end after $(((SECONDS - started) / 60)) minutes"
}

restless() {
  BACH_RESTLESS_SEED=$(od -An -N8 -tx8 /dev/urandom | tr -d ' ')
  export BACH_RESTLESS_SEED BACH_RESTLESS=1800
  cargo test -p bach-core --lib --locked -- --ignored --exact --nocapture \
    wayland::restless::a_long_time_of_everything_that_happens_at_the_locked_session
}

try clippy cargo clippy --workspace --all-targets --locked -- -D warnings
try tests cargo test --workspace --locked
try wlcs cargo xtask wlcs
try vm-test env BACH_VM_THOUSAND_RESTARTS=1 cargo xtask vm-test
if [ "${1:-}" != quick ]; then
  try restless-lock restless
  try planted-bugs cargo xtask plant-bugs
  try planted-vm-bugs cargo xtask plant-vm-bugs
fi
exit "$failed"
