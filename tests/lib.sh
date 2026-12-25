# shellcheck shell=bash
# Small helpers for the tests.
FAILS=0
pass() { echo "  ok    $1"; }
fail() { echo "  FAIL  $1"; FAILS=$((FAILS + 1)); [ ! -f "$OUT" ] || sed 's/^/        | /' "$OUT"; }
# expect TEXT CODE COMMAND...: runs it, output in $OUT
expect() {
  local text=$1 want=$2 got
  shift 2
  "$@" >"$OUT" 2>&1 </dev/null
  got=$?
  if [ "$got" = "$want" ]; then pass "$text"; else fail "$text (exit code $got, not $want)"; fi
}
has() { if grep -qF -- "$2" "$OUT"; then pass "$1"; else fail "$1 (no '$2')"; fi; }
yes() { local text=$1; shift; if "$@"; then pass "$text"; else fail "$text"; fi; }
no() { local text=$1; shift; if "$@"; then fail "$text"; else pass "$text"; fi; }
# All files below HOME with mode, time and content; without what the stand-ins write.
snapshot() {
  (cd "$1" && find . -mindepth 1 \( -name calls -o -name .standin-systemd -o -path ./.cache/sccache \) -prune -o -printf '%p %m %T@ %l\n' -type f -exec sha256sum {} + | sort)
}
same() { # TEXT BEFORE: HOME is as it was
  snapshot "$HOME" >"$OUT.now"
  if diff "$2" "$OUT.now" >"$OUT"; then pass "$1"; else fail "$1"; fi
}
result() { echo; if [ "$FAILS" = 0 ]; then echo "All passed."; else echo "$FAILS failed."; exit 1; fi; }
