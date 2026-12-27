#!/bin/bash
# Runs in a login shell of MSYS2 on a machine of GitHub: the real coor, sccache and buildq go in,
# are used, and go out again. Do not run it on your own machine: it writes into your home folder.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "only for GitHub Actions" >&2; exit 1; }
case "$(uname -s)" in MINGW* | MSYS*) ;; *) echo "this is not MSYS2" >&2; exit 1 ;; esac

export PATH="$HOME/.local/bin:$PATH"
homebase=$(realpath "$1")
say() { printf '\n== %s\n' "$*"; }

say "the names of the packages"
pacman -Sy --noconfirm --needed git curl mingw-w64-ucrt-x86_64-sccache
pacman -Si mingw-w64-ucrt-x86_64-github-cli > pacman.txt

say "look"
"$homebase" check || [ $? = 1 ]
"$homebase" check --json > look.json || [ $? = 1 ]
grep '"part": "PATH"' look.json | grep '"ok"'

say "what is not there yet says so"
for words in "" setup "worker add anna" login; do
  # shellcheck disable=SC2086
  if "$homebase" $words > out.txt 2>&1; then exit 1; fi
  grep -i "on Windows" out.txt
done

say "a dry run changes nothing"
"$homebase" install coor sccache buildq --dry-run
test ! -e "$HOME/.local/bin/coor.exe"

say "install, twice"
"$homebase" install coor sccache buildq
"$homebase" install coor sccache buildq | tee again.txt
grep "Nothing changed." again.txt

say "use"
coor --version
buildq --status
buildq cargo --version
grep sccache "$(cygpath "$USERPROFILE")/.cargo/config.toml"
"$homebase" update

say "remove"
"$homebase" remove coor sccache buildq
test ! -e "$HOME/.local/bin/coor.exe"
test ! -e "$HOME/.local/bin/buildq.exe"
if grep sccache "$(cygpath "$USERPROFILE")/.cargo/config.toml"; then exit 1; fi
say "all good"
