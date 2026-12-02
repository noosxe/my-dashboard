# Sourced by scripts/verify.sh (docs/0088 D8): refuses commands that would
# build or run something with release semantics. A release build is the
# real app; agents only use debug builds.
#
# verify_refusal <arg…> prints the reason and returns 0 when the command
# must be refused, returns 1 when it may run. It starts no container.
#
# The scan is on the words of the arguments, `bash -c '…'` strings
# included. It cannot see a variable expanded later (`sh -c 'cargo build
# $FLAG'`).

verify_refusal() {
  local env_var
  env_var=$(env | grep -E '^CARGO_PROFILE_[A-Za-z0-9_]*_DEBUG_ASSERTIONS=' | head -n1 | cut -d= -f1 || true)
  if [ -n "$env_var" ]; then
    echo "$env_var in the environment switches debug assertions for a profile"
    return 0
  fi

  local joined=" $* "
  case "$joined" in
    *debug-assertions* | *DEBUG_ASSERTIONS*)
      echo "debug assertions must stay on: a build without them is a release build"
      return 0
      ;;
  esac

  # Words: quotes dropped, command separators made words of their own.
  local text=${joined//\"/}
  text=${text//\'/}
  text=${text//;/ ; }
  text=${text//&/ ; }
  text=${text//|/ ; }
  text=${text//(/ ; }
  text=${text//)/ ; }
  local -a words
  read -r -d '' -a words <<<"$text" || true

  local word prev= in_cargo= sub_seen= after_dd= profile
  for word in "${words[@]}"; do
    if [ "$word" = ";" ]; then
      in_cargo= sub_seen= after_dd= prev=
      continue
    fi
    if [ "$word" = cargo ]; then
      in_cargo=1 sub_seen= after_dd=
      prev=$word
      continue
    fi
    if [ -n "$after_dd" ]; then
      # Arguments of the program cargo runs, not cargo's own.
      prev=$word
      continue
    fi
    if [ "$word" = -- ]; then
      after_dd=1
      prev=$word
      continue
    fi
    case "$word" in
      --release)
        echo "--release builds the real app"
        return 0
        ;;
      --profile | --profile=*)
        if [ "$word" = --profile ]; then profile=; else profile=${word#--profile=}; fi
        # The value is the next word; checked on the next turn.
        ;;
    esac
    if [ "$prev" = --profile ]; then
      profile=$word
    fi
    if [ -n "${profile:-}" ] && [ "$profile" != dev ] && [ "$profile" != test ]; then
      echo "--profile $profile is not dev or test"
      return 0
    fi
    profile=
    if [ -n "$in_cargo" ]; then
      case "$word" in
        -*r*)
          # Short flags only: no `--long`, no `-Zname-with-hyphen`.
          if [[ $word =~ ^-[a-zA-Z]+$ ]]; then
            echo "$word contains -r, which is --release"
            return 0
          fi
          ;;
      esac
      if [ -z "$sub_seen" ]; then
        case "$word" in
          -* | +*) ;;
          bench | install)
            echo "cargo $word builds with a release profile"
            return 0
            ;;
          *) sub_seen=1 ;;
        esac
      fi
    fi
    prev=$word
  done
  return 1
}
