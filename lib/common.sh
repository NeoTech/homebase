# shellcheck shell=bash
# Messages, records and files. Sourced by homebase.

[ -n "${HOME:-}" ] && [ -d "$HOME" ] || { echo "homebase: HOME is not a folder" >&2; exit 1; }
BIN=$HOME/.local/bin
STATE=$HOME/.local/state/homebase # what homebase put in: files, dirs, pins/, previous/
UNITS=$HOME/.config/systemd/user
DRY=0
CHANGES=0
WORK=
ON_PATH=0
case ":$PATH:" in *":$BIN:"*) ON_PATH=1 ;; esac
PATH=$BIN:$PATH
trap '[ -z "$WORK" ] || rm -rf "$WORK"' EXIT
trap 'exit 130' INT TERM HUP

die() { echo "homebase: $*" >&2; exit 2; }
head_line() { echo "== $1"; }
ok() { echo "ok      $*"; }
todo() { echo "TO DO   $*"; }
bad() { echo "FAILED  $*" >&2; }

# change TEXT: says what comes now. False with --check, so: change "..." || return 0
change() {
  CHANGES=$((CHANGES + 1))
  if [ "$DRY" = 1 ]; then echo "would   $*"; return 1; fi
  echo "change  $*"
}

finish() {
  if [ "$CHANGES" = 0 ]; then
    echo "Nothing changed."
  elif [ "$DRY" = 1 ]; then
    echo "Nothing changed. $CHANGES things would change."
  fi
  [ "$1" = 0 ] || echo "Not complete: see the lines above." >&2
  exit "$1"
}

# A private folder for downloads and builds. On the disk, not in /tmp, which can be in memory.
work_folder() {
  [ -z "$WORK" ] || return 0
  make_dirs "$HOME/.cache/homebase" && WORK=$(mktemp -d "$HOME/.cache/homebase/work.XXXXXX")
}

sum() { sha256sum <"$1" | cut -d' ' -f1; }

# Makes a folder, and writes down each one that was not there.
make_dirs() {
  local dir=$1 new=()
  while [ ! -d "$dir" ]; do
    new+=("$dir")
    dir=$(dirname "$dir")
  done
  [ ${#new[@]} -gt 0 ] || return 0
  mkdir -p "$1" && make_dirs "$STATE" && printf '%s\n' "${new[@]}" >>"$STATE/dirs"
}

# The records: one line for each file, "tool sha256 path".
recorded() { [ -f "$STATE/files" ] && P=$1 awk '{ p = $0; sub(/^[^ ]+ [^ ]+ /, "", p) } p == ENVIRON["P"] { print $2 }' "$STATE/files"; }
mine() { [ -n "$(recorded "$1")" ]; }
unchanged() { [ -f "$1" ] && [ "$(recorded "$1")" = "$(sum "$1")" ]; }
forget() {
  mine "$1" || return 0
  P=$1 awk '{ p = $0; sub(/^[^ ]+ [^ ]+ /, "", p) } p != ENVIRON["P"]' "$STATE/files" >"$STATE/files.new" &&
    mv "$STATE/files.new" "$STATE/files"
}
record() { make_dirs "$STATE" && forget "$2" && echo "$1 $(sum "$2") $2" >>"$STATE/files"; }

# put TOOL FILE keep|refresh TEXT: writes a file, but never over one that is not from homebase or
# that somebody changed. keep: written once. Returns 2 if a file of the user stays in the way.
put() {
  local tool=$1 file=$2 mode=$3 text=$4
  if [ -e "$file" ] || [ -L "$file" ]; then
    if [ -f "$file" ] && [ "$(cat "$file")" = "$text" ]; then ok "$file"; return 0; fi
    if ! mine "$file"; then ok "$file is yours; not changed"; return 2; fi
    if ! unchanged "$file"; then
      ok "$file was changed by you; not changed"
      [ "$mode" = keep ] || return 2
      return 0
    fi
    if [ "$mode" = keep ]; then ok "$file"; return 0; fi
  fi
  change "write $file" || return 0
  if make_dirs "$(dirname "$file")" && printf '%s\n' "$text" >"$file.new" && mv "$file.new" "$file"; then
    record "$tool" "$file"
  else
    bad "cannot write $file"
    return 1
  fi
}

# fill TEMPLATE NAME=VALUE...: a file of settings/ with its @NAME@ filled in.
fill() {
  local text pair
  text=$(cat "$ROOT/settings/$1") || return 1
  shift
  for pair in "$@"; do text=${text//"@${pair%%=*}@"/"${pair#*=}"}; done
  printf '%s\n' "$text"
}

user_systemd() { command -v systemctl >/dev/null && systemctl --user show-environment >/dev/null 2>&1; }
lingers() { [ "$(loginctl show-user "$(id -un)" --property=Linger --value 2>/dev/null)" = yes ]; }
active() { systemctl --user is-active --quiet "$1" 2>/dev/null; }

# The machine: processors, memory and free disk in GB.
measure() {
  CPUS=$(nproc)
  MEM=$(awk '/^MemTotal/ { printf "%d", $2 / 1048576 + 0.5 }' /proc/meminfo)
  DISK=$(df -Pk "$HOME" | awk 'NR == 2 { printf "%d", $4 / 1048576 }')
}
between() { local n=$1; [ "$n" -ge "$2" ] || n=$2; [ "$n" -le "$3" ] || n=$3; echo "$n"; }
