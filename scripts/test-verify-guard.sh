#!/usr/bin/env bash
# Tests for scripts/lib/verify-guard.sh (docs/0088 D8). Starts no container:
#   scripts/test-verify-guard.sh
set -uo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=lib/verify-guard.sh
. scripts/lib/verify-guard.sh
unset $(env | grep -oE '^CARGO_PROFILE_[A-Za-z0-9_]*_DEBUG_ASSERTIONS' || true) 2>/dev/null

fail=0
refused() {
  if verify_refusal "$@" >/dev/null; then :; else echo "FAIL: should refuse: $*"; fail=1; fi
}
allowed() {
  if verify_refusal "$@" >/dev/null; then echo "FAIL: should allow: $*"; fail=1; fi
}

refused cargo build --release
refused cargo test --release -p x
refused cargo build -r
refused bash -c "cargo build --release"
refused bash -c "cargo run -r"
refused cargo build --profile release
refused cargo build --profile=release
refused cargo build --profile custom
refused bash -c 'cargo build --profile "release"'
refused bash -c "cargo build --profile 'custom'"
refused bash -c "cargo build --profile='custom'"
refused cargo build --config profile.dev.debug-assertions=false
refused cargo build --config=profile.dev.debug-assertions=false
refused env RUSTFLAGS="-C debug-assertions=off" cargo build
refused env CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false cargo build
refused bash -c "CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=0 cargo test"

allowed cargo fmt --all --check
allowed cargo clippy --workspace --all-targets -- -D warnings
allowed cargo test --workspace
allowed cargo build --profile dev
allowed bash -c 'cargo build --profile "dev"'
allowed cargo test -p dashboard-debug debug_assertions_off_exits_with_a_message
allowed grep debug_assertions crates
allowed cargo build --profile=test
allowed cargo check --workspace
allowed bash
allowed bash -c "ls -r"
allowed cargo test -- --release-notes

export CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false
refused cargo build
unset CARGO_PROFILE_DEV_DEBUG_ASSERTIONS
allowed cargo build

# The script itself refuses before starting anything (exit 2, no docker).
out=$(bash scripts/verify.sh cargo build --release 2>&1)
rc=$?
if [ "$rc" != 2 ] || ! printf '%s' "$out" | grep -q "refused"; then
  echo "FAIL: verify.sh did not refuse --release (rc=$rc): $out"; fail=1
fi

[ "$fail" = 0 ] && echo "verify-guard: all cases pass"
exit "$fail"
