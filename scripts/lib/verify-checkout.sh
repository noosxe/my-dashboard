#!/usr/bin/env bash
# Runs inside the verification container, in front of the user's command
# (started by scripts/verify.sh; docs/0071 D6).
#
# Every checkout is mounted at /work and shares one target volume, and
# cargo judges freshness by path and modification time, so another
# checkout's newer build would pass for this one's. When the volume was
# last used by a different checkout, touch the workspace's own sources so
# cargo rebuilds them; dependencies stay warm.
#
# stdout belongs to the user's command: messages go to stderr.
set -euo pipefail

: "${VERIFY_CHECKOUT:?set by scripts/verify.sh}"
marker="${CARGO_TARGET_DIR:?}/.verify-checkout"

if [ "$(cat "$marker" 2>/dev/null || true)" != "$VERIFY_CHECKOUT" ]; then
  echo "verify.sh: target volume last used by another checkout; touching workspace sources" >&2
  # Everything the build reads from the tree lives under these.
  find crates Cargo.toml Cargo.lock -type f -exec touch {} +
  # Recorded only after the touch succeeded, so a failed one is retried.
  printf '%s\n' "$VERIFY_CHECKOUT" > "$marker"
fi

# No command means the image's default, an interactive shell.
[ $# -gt 0 ] || set -- bash
exec "$@"
