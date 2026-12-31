#!/usr/bin/env bash
# Canonical entry into the containerized verification environment
# (docs/0071). Runs any command inside the Linux verification image with
# the repo bind-mounted at /work and the warm cargo caches attached:
#
#   scripts/verify.sh cargo fmt --all --check
#   scripts/verify.sh cargo clippy --workspace --all-targets -- -D warnings
#   scripts/verify.sh cargo test --workspace
#   scripts/verify.sh bash                  # interactive shell in the env
#
# Opt-in GPU mode, for performance measurements only (docs/0071 D10):
#
#   scripts/verify.sh --gpu auto <cmd…>             # first Mesa AMD render node
#   scripts/verify.sh --gpu /dev/dri/renderD128 <cmd…>
#
# The default mode stays on software rendering so goldens reproduce.
#
# Runs on Docker or Podman: the first of the two that works for this user,
# or the one VERIFY_ENGINE=docker|podman names (docs/0071 D7).
#
# All checkouts share one target volume: after a switch, the workspace
# sources are touched so cargo rebuilds them (docs/0071 D6). Run one
# verification container at a time.
#
# Refused: --release, --profile other than dev or test, debug-assertions
# in arguments or --config, CARGO_PROFILE_*_DEBUG_ASSERTIONS in the
# environment (docs/0088 D8).
#
# The receipt sequence (docs/0065, docs/0010 §3) runs through the same
# door — see docs/0071 §4 for the canonical commands.
set -euo pipefail
cd "$(dirname "$0")/.."

# Refuse anything with release semantics, before any container starts
# (docs/0088 D8). The in-container environment is not the host's, but the
# rule is the same everywhere. Tested by scripts/test-verify-guard.sh.
. scripts/lib/verify-guard.sh
if reason=$(verify_refusal "$@"); then
  echo "verify.sh: refused: $reason (docs/0088 D8)" >&2
  exit 2
fi

. scripts/lib/verify-engine.sh
ENGINE=$(verify_engine) || exit 1

IMAGE=my-dashboard-verify
GPU_ARGS=()
TARGET=verify

if [ "${1:-}" = "--gpu" ]; then
  [ $# -ge 3 ] || { echo "usage: verify.sh --gpu <render-node|auto> <cmd…>" >&2; exit 2; }
  NODE=$2
  shift 2
  if [ "$NODE" = auto ]; then
    # Vendor 0x1002 is AMD; the card order of render nodes varies per boot.
    NODE=
    for v in /sys/class/drm/renderD*/device/vendor; do
      if [ "$(cat "$v")" = 0x1002 ]; then
        NODE=/dev/dri/$(basename "$(dirname "$(dirname "$v")")")
        break
      fi
    done
    [ -n "$NODE" ] || { echo "verify.sh: no AMD render node found" >&2; exit 1; }
  fi
  [ -c "$NODE" ] || { echo "verify.sh: $NODE is not a render node" >&2; exit 1; }
  # The container user must be able to open the node: join its group.
  # Rootless Podman can't add a group by number (the host's id is not mapped
  # into the container); `keep-groups` keeps the caller's groups instead.
  # Remote Podman (a client talking to a service) refuses that too, so there
  # only a node that is open to everyone works.
  # `docker` may itself be Podman, and a symlink to it even reports itself as
  # docker, so ask for a field only Podman's `info` has.
  case "$("$ENGINE" info --format '{{.Host.ServiceIsRemote}}' 2>/dev/null)" in
    true)
      GROUP=
      echo "verify.sh: remote Podman can't pass on your groups: $NODE must be open to all users" >&2
      ;;
    false) GROUP=keep-groups ;;
    *) GROUP=$(stat -c %g "$NODE") ;;
  esac
  GPU_ARGS=(--device "$NODE" ${GROUP:+--group-add "$GROUP"}
    -e WLR_RENDERER=gles2 -e WLR_RENDER_DRM_DEVICE="$NODE")
  TARGET=verify-gpu
  IMAGE=my-dashboard-verify-gpu
  echo "verify.sh: GPU mode on $NODE (not for goldens or receipts)" >&2
fi

# Rebuild only when the Dockerfile changed (content-hash layers make the
# no-op case fast); id to stderr so stdout stays clean for pipelines.
"$ENGINE" build -q --target "$TARGET" -t "$IMAGE" "$(dirname "$0")/../docker" 1>&2

# Identifies this checkout to the in-container freshness check (D6). A
# hash, so the host path itself never reaches the container's output.
if command -v sha256sum >/dev/null; then SHA256=(sha256sum); else SHA256=(shasum -a 256); fi
CHECKOUT=$(pwd -P | "${SHA256[@]}" | cut -c1-16)

TTY=
[ -t 0 ] && TTY=-t

exec "$ENGINE" run --rm -i $TTY ${GPU_ARGS[@]+"${GPU_ARGS[@]}"} \
  -v "$PWD":/work -w /work \
  -v gpui-diff-cargo-cache:/usr/local/cargo \
  -v gpui-diff-target:/tmp/target \
  -e VERIFY_CHECKOUT="$CHECKOUT" \
  "$IMAGE" bash /work/scripts/lib/verify-checkout.sh "$@"
