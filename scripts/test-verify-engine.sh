#!/usr/bin/env bash
# Tests for the engine choice in scripts/verify.sh (docs/0071 D7), with stub
# `docker` and `podman` binaries. Starts no container:
#   scripts/test-verify-engine.sh
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
log=$tmp/calls

# A PATH holding only the tools verify.sh needs, so that the real engines of
# the machine are never found.
mkdir "$tmp/tools" "$tmp/bin"
for tool in bash dirname env grep head cut cat stat basename sha256sum shasum; do
  if path=$(command -v "$tool"); then ln -s "$path" "$tmp/tools/$tool"; fi
done
bash_bin=$(command -v bash)

# stub <name> <ps exit status> [remote: true|false|none] [version text]
# `remote` is what `info` answers for Podman's ServiceIsRemote; `none` fails as
# Docker, which has no such field. It defaults by name.
stub() {
  local remote=${3:-}
  if [ -z "$remote" ]; then
    if [ "$1" = podman ]; then remote=false; else remote=none; fi
  fi
  cat >"$tmp/bin/$1" <<STUB
#!$bash_bin
case "\$1" in
  ps) exit $2 ;;
  info) if [ $remote = none ]; then echo "template error" >&2; exit 1; fi; echo $remote ;;
  --version) echo "${4:-$1 version 1.0}" ;;
  *) echo "$1 \$*" >>"$log" ;;
esac
STUB
  chmod +x "$tmp/bin/$1"
}
reset() { rm -f "$tmp/bin/"* "$log"; }

# run [VAR=value…] -- <verify.sh args…>: sets rc, out and calls.
run() {
  local -a vars=()
  while [ "$1" != -- ]; do
    vars+=("$1")
    shift
  done
  shift
  rm -f "$log"
  out=$(env -u VERIFY_ENGINE ${vars[@]+"${vars[@]}"} PATH="$tmp/bin:$tmp/tools" \
    "$bash_bin" scripts/verify.sh "$@" 2>&1)
  rc=$?
  calls=$(cat "$log" 2>/dev/null || true)
}

fail=0
# uses <engine> <case>: the engine built and ran, and nothing else was called.
uses() {
  if [ "$rc" != 0 ] ||
    ! printf '%s\n' "$calls" | grep -q "^$1 build " ||
    ! printf '%s\n' "$calls" | grep -q "^$1 run " ||
    printf '%s\n' "$calls" | grep -qv "^$1 "; then
    echo "FAIL: $2: expected $1 (rc=$rc): $out $calls"
    fail=1
  fi
}
# errors <text> <case>: exit 1 with the text, and no build or run.
errors() {
  if [ "$rc" != 1 ] || [ -n "$calls" ] || ! printf '%s' "$out" | grep -qF -- "$1"; then
    echo "FAIL: $2: expected error '$1' (rc=$rc): $out $calls"
    fail=1
  fi
}

reset && stub docker 0 && stub podman 0
run -- true
uses docker "both usable"
run VERIFY_ENGINE=podman -- true
uses podman "override to podman"
run VERIFY_ENGINE=docker -- true
uses docker "override to docker"
run VERIFY_ENGINE= -- true
uses docker "empty override"
run VERIFY_ENGINE=nerdctl -- true
errors "must be docker or podman" "unknown override"

reset && stub docker 1 && stub podman 0
run -- true
uses podman "docker installed but not usable"
run VERIFY_ENGINE=docker -- true
errors "VERIFY_ENGINE=docker" "forced engine not usable"

reset && stub podman 0
run -- true
uses podman "podman only"
run VERIFY_ENGINE=docker -- true
errors "VERIFY_ENGINE=docker" "forced engine not installed"

reset && stub docker 0
run -- true
uses docker "docker only"

reset && stub docker 1 && stub podman 1
run -- true
errors "no usable container engine" "neither usable"
reset
run -- true
errors "no usable container engine" "neither installed"

# GPU mode: the group argument differs by engine. /dev/null stands in for a
# render node (a character device).
reset && stub podman 0
run -- --gpu /dev/null true
uses podman "gpu on podman"
printf '%s\n' "$calls" | grep -q -- "--group-add keep-groups " ||
  { echo "FAIL: gpu on podman: no keep-groups: $calls"; fail=1; }

reset && stub podman 0 true
run -- --gpu /dev/null true
uses podman "gpu on remote podman"
printf '%s\n' "$calls" | grep -q -- "--group-add" &&
  { echo "FAIL: gpu on remote podman: unexpected --group-add: $calls"; fail=1; }

# A `docker` symlinked to Podman reports itself as docker.
reset && stub docker 0 false "docker version 1.0"
run -- --gpu /dev/null true
printf '%s\n' "$calls" | grep -q -- "--group-add keep-groups " ||
  { echo "FAIL: gpu on a docker that is podman: no keep-groups: $calls"; fail=1; }

# `stat -c` is GNU, as is the Linux host that has render nodes.
if gid=$(stat -c %g /dev/null 2>/dev/null); then
  reset && stub docker 0
  run -- --gpu /dev/null true
  uses docker "gpu on docker"
  printf '%s\n' "$calls" | grep -q -- "--group-add $gid " ||
    { echo "FAIL: gpu on docker: no group id: $calls"; fail=1; }
fi

[ "$fail" = 0 ] && echo "verify-engine: all cases pass"
exit "$fail"
