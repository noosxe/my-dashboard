# shellcheck shell=bash
# Sourced by scripts/verify.sh (docs/0071 D7): picks the container engine.
#
# verify_engine prints `docker` or `podman`. VERIFY_ENGINE forces one.
# Without it, the first of docker and podman that is installed and works for
# this user is taken. "Works" means `ps -q` succeeds: it has to reach the
# daemon, where some versions of `docker info` exit 0 without one. When none does, it explains on stderr and
# returns 1. Tested by scripts/test-verify-engine.sh.

verify_engine_usable() {
  command -v "$1" >/dev/null 2>&1 && "$1" ps -q >/dev/null 2>&1
}

verify_engine() {
  local engine
  case "${VERIFY_ENGINE:-}" in
    docker | podman)
      if verify_engine_usable "$VERIFY_ENGINE"; then
        echo "$VERIFY_ENGINE"
        return 0
      fi
      echo "verify.sh: VERIFY_ENGINE=$VERIFY_ENGINE, but $VERIFY_ENGINE is not installed or not usable by this user (try: $VERIFY_ENGINE ps)" >&2
      return 1
      ;;
    '')
      for engine in docker podman; do
        if verify_engine_usable "$engine"; then
          echo "$engine"
          return 0
        fi
      done
      echo "verify.sh: no usable container engine: install Docker or Podman and check that 'docker ps' or 'podman ps' works for this user" >&2
      return 1
      ;;
    *)
      echo "verify.sh: VERIFY_ENGINE must be docker or podman, not '$VERIFY_ENGINE'" >&2
      return 1
      ;;
  esac
}
