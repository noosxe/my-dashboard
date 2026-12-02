# Sourced by scripts/verify.sh (docs/0088 D8): refuses commands that would
# build or run something with release semantics. A release build is the
# real app; agents only use debug builds.
#
# verify_refusal <arg…> prints the reason and returns 0 when the command
# must be refused, returns 1 when it may run. It starts no container.

verify_refusal() {
  local joined=" $* " word prev= seen_cargo=
  local env_var
  env_var=$(env | grep -E '^CARGO_PROFILE_[A-Za-z0-9_]*_DEBUG_ASSERTIONS=' | head -n1 | cut -d= -f1 || true)
  if [ -n "$env_var" ]; then
    echo "$env_var in the environment switches debug assertions off or on for a profile"
    return 0
  fi
  case "$joined" in
    *debug-assertions* | *DEBUG_ASSERTIONS* | *debug_assertions*)
      echo "debug assertions must stay on: a build without them is a release build"
      return 0
      ;;
  esac
  if printf '%s' "$joined" | grep -Eq -- '(^|[^[:alnum:]_-])--release([^[:alnum:]_-]|$)'; then
    echo "--release builds the real app"
    return 0
  fi
  local profile
  profile=$(printf '%s' "$joined" | grep -Eo -- '--profile[ =]+[^ ;&|)"'"'"']+' | head -n1 | sed -E 's/--profile[ =]+//' || true)
  if [ -n "$profile" ] && [ "$profile" != dev ] && [ "$profile" != test ]; then
    echo "--profile $profile is not dev or test"
    return 0
  fi
  # `-r` is cargo's short form of --release, only after a cargo word.
  for word in "$@"; do
    case "$word" in
      cargo) seen_cargo=1 ;;
      -r) [ -n "$seen_cargo" ] && { echo "-r is --release"; return 0; } ;;
    esac
  done
  if printf '%s' "$joined" | grep -Eq -- '(^|[ ;&|(])cargo( +[^ ;&|]+)* +-r( |$)'; then
    echo "-r is --release"
    return 0
  fi
  return 1
}
