#!/usr/bin/env bash
# Runs homebase with stand-ins for coor, systemd, sccache, buildq, roost and cargo, each time in
# a new HOME. It sees only the programs that are linked below, so it cannot reach real ones.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
REPO=$PWD
PLACE=${TEST_FOLDER:-$HOME/.cache}
mkdir -p "$PLACE" && BASE=$(mktemp -d "$PLACE/homebase-test.XXXXXX") || exit 1
OUT=$BASE/out
# shellcheck source=tests/lib.sh
. tests/lib.sh
trap 'for p in "$BASE"/*/listener; do [ ! -f "$p" ] || kill "$(cat "$p")" 2>/dev/null; done; rm -rf "$BASE"' EXIT

mkdir "$BASE/tools" "$BASE/src"
for p in bash sh env awk basename cat chmod cmp cp cut date df dirname find git grep head id install \
  ln ls mkdir mktemp mv nice nproc python3 readlink rm rmdir sed sha256sum sleep sort stat tac tail \
  timeout touch uname; do
  ln -s "$(command -v $p)" "$BASE/tools/$p" || exit 1
done
for p in systemctl loginctl sccache cargo; do cp "tests/standins/$p" "$BASE/tools/"; done
for p in tmux curl gh; do printf '#!/bin/sh\n' >"$BASE/tools/$p"; chmod +x "$BASE/tools/$p"; done
for p in coor buildq roost; do mkdir "$BASE/src/$p"; cp "tests/standins/$p" "$BASE/src/$p/"; done
chmod -R u+x "$BASE/tools" "$BASE/src"

PORT=$((20000 + RANDOM % 10000))
new_home() { HOME=$BASE/$1; mkdir "$HOME"; PORT=$((PORT + 1)); echo; echo "$2"; }
# hb ARGS: homebase with nothing of the real environment. HB is the copy to run; WITH has more variables.
HB=$REPO/homebase
WITH=()
SRC=(HOMEBASE_SRC_COOR="$BASE/src/coor" HOMEBASE_SRC_BUILDQ="$BASE/src/buildq" HOMEBASE_SRC_ROOST="$BASE/src/roost")
hb() { env -i HOME="$HOME" PATH="$BASE/tools" SCCACHE_SERVER_PORT="$PORT" "${SRC[@]}" ${WITH[@]+"${WITH[@]}"} "$HB" "$@"; }

new_home missing "Tools are missing"
mv "$BASE/tools/tmux" "$BASE/tools/sccache" "$BASE/tools/loginctl" "$BASE/src/"
mv "$BASE/tools/systemctl" "$BASE/src/"
snapshot "$HOME" >"$BASE/before"
expect "check says that it is not complete" 1 hb check
has "check names tmux" "FIX   tmux"
has "check names sccache" "FIX   sccache"
has "check names systemd" "FIX   systemd"
expect "sccache cannot go in" 1 hb install sccache
same "nothing was written" "$BASE/before"
mv "$BASE/src/sccache" "$BASE/tools/"
expect "sccache without systemd: not complete" 1 hb install sccache
has "it says why" "no systemd for this user"
same "still nothing was written" "$BASE/before"
mv "$BASE/src/tmux" "$BASE/src/loginctl" "$BASE/src/systemctl" "$BASE/tools/"
expect "a wrong name of a tool" 2 hb install emacs
expect "a wrong command" 2 hb instal
expect "workers without coor" 1 hb workers anna

new_home full "Everything, in an empty HOME"
mkdir -m 700 "$HOME/admin" && echo 'admin_secret = "SECRET-admin"' >"$HOME/admin/credentials"
snapshot "$HOME" >"$BASE/empty"
expect "install --check" 0 hb install --check
has "it says what would change" "would   install buildq"
same "install --check changes nothing" "$BASE/empty"
expect "install" 0 hb install
has "it says how to connect to a broker" "coor join"
for f in .local/bin/coor .local/bin/buildq .local/bin/roost .config/sccache/config .config/buildq/config \
  .config/systemd/user/sccache.service .cargo/config.toml; do
  yes "$f is there" test -s "$HOME/$f"
done
no "no @NAME@ stays in a settings file" grep -rqE '@[A-Z]+@' "$HOME/.config" "$HOME/.cargo"
no "the work folder is gone" compgen -G "$HOME/.cache/homebase/*"
snapshot "$HOME" >"$BASE/before"
expect "install again" 0 hb install
has "it says so" "Nothing changed."
same "the second install changes nothing" "$BASE/before"

expect "workers --check" 0 hb workers --check --admin-home "$HOME/admin" anna ben
same "workers --check changes nothing" "$BASE/before"
expect "an admin role is refused" 2 hb workers --role admin anna
expect "a bad name is refused" 2 hb workers "../x"
expect "two agents" 0 hb workers --admin-home "$HOME/admin" anna ben
no "no token on the screen" grep -q SECRET "$OUT"
no "no token on a command line" grep -q SECRET "$HOME/calls"
yes "each has its own token" grep -q SECRET-ben "$HOME/agents/ben/coor/credentials"
yes "the token is private" test "$(stat -c %a "$HOME/agents/ben/coor/credentials")" = 600
yes "nothing is left of the tokens" test "$(grep -rl --exclude-dir=.local SECRET- "$HOME" | wc -l)" = 3
yes "roost knows both" test "$(grep -c '^\[\[session\]\]' "$HOME/.config/roost/config.toml")" = 2
yes "the rules for builds are there" test -s "$HOME/agents/anna/CLAUDE.md"
expect "roost starts" 0 hb install roost
yes "the timer is on" test -e "$HOME/.standin-systemd/roost.timer"
expect "a third agent, with the GitHub sign-in" 0 hb workers cara
yes "roost knows it" grep -q '"cara"' "$HOME/.config/roost/config.toml"
snapshot "$HOME" >"$BASE/before"
expect "workers again" 0 hb workers anna ben cara
expect "install again" 0 hb install
same "nothing changes" "$BASE/before"

WITH=(PATH="$HOME/.local/bin:$BASE/tools")
expect "doctor: all is well" 0 hb doctor
touch "$HOME/sccache-hangs"
expect "doctor sees a server that hangs" 1 hb doctor
has "and says what to do" "systemctl --user restart sccache"
rm "$HOME/sccache-hangs"
same "doctor changes nothing" "$BASE/before"
WITH=()

echo "# new" >>"$BASE/src/buildq/buildq"
echo 1 >"$HOME/builds"
expect "no update of buildq while a build runs" 1 hb update buildq
rm "$HOME/builds"
expect "update --check" 0 hb update --check
same "update --check changes nothing" "$BASE/before"
expect "update" 0 hb update
yes "the new buildq is in" grep -q '# new' "$HOME/.local/bin/buildq"
expect "back to the version before" 0 hb update --back buildq
no "the old buildq is in" grep -q '# new' "$HOME/.local/bin/buildq"
expect "there is no version before for roost" 1 hb update --back roost

snapshot "$HOME" >"$BASE/before"
expect "uninstall --check" 0 hb uninstall --check
same "uninstall --check changes nothing" "$BASE/before"
expect "uninstall one tool" 0 hb uninstall buildq
no "buildq is gone" test -e "$HOME/.local/bin/buildq"
yes "roost is still there" test -e "$HOME/.local/bin/roost"
expect "uninstall" 0 hb uninstall
no "the timer is off" test -e "$HOME/.standin-systemd/roost.timer"
no "sccache is off" test -e "$HOME/.standin-systemd/sccache"
yes "the logins of the agents stay" test -s "$HOME/agents/anna/coor/credentials"
rm -rf "$HOME/agents" "$HOME/.standin-linger" "$HOME/listener"
same "HOME is as before the install" "$BASE/empty"

new_home own "Files of the user are there already"
mkdir -p "$HOME"/.cargo "$HOME"/.config/{buildq,sccache,roost,systemd/user} "$HOME/.local/bin"
echo '[net]' >"$HOME/.cargo/config.toml"
echo 'threads = 2' >"$HOME/.config/buildq/config"
echo '# mine' >"$HOME/.config/sccache/config"
echo '# mine' >"$HOME/.config/roost/config.toml"
cp "$BASE/src/roost/roost" "$HOME/.local/bin/roost"
snapshot "$HOME" | grep -v '^\.[^ ]* 7' >"$BASE/own.before"
yes "the test sees these files" test "$(wc -l <"$BASE/own.before")" -ge 9
expect "install" 0 hb install
has "it shows the lines for cargo" 'rustc-wrapper = "sccache"'
expect "an agent" 0 hb workers anna
has "it shows the lines for roost" 'name = "anna"'
echo 'max_runs = 1' >>"$HOME/.config/systemd/user/sccache.service"
expect "install after a change by hand" 0 hb install
has "it sees the change" "sccache.service was changed by you"
expect "update" 0 hb update
expect "uninstall" 0 hb uninstall
yes "a changed file stays" test -s "$HOME/.config/systemd/user/sccache.service"
snapshot "$HOME" >"$BASE/now"
no "each file of the user is as it was" grep -vxFf "$BASE/now" "$BASE/own.before"
kill "$(cat "$HOME/listener")" 2>/dev/null

new_home pins "The versions file: a git address and a commit"
cp -R "$REPO" "$BASE/copy"
HB=$BASE/copy/homebase
SRC=()
git init -q "$BASE/git" && mkdir "$BASE/git/src" && cp tests/standins/buildq "$BASE/git/src/buildq"
commit() { git -C "$BASE/git" add . && git -C "$BASE/git" -c user.name=t -c user.email=t@example.com commit -qm "$1" && git -C "$BASE/git" rev-parse HEAD; }
one=$(commit one)
echo "# two" >>"$BASE/git/src/buildq"
two=$(commit two)
pin_to() { sed -i "s|^BUILDQ_URL=.*|BUILDQ_URL=file://$BASE/git|; s|^BUILDQ_COMMIT=.*|BUILDQ_COMMIT=$1|" "$BASE/copy/versions"; }
pin_to 1111111111111111111111111111111111111111
expect "a commit that does not exist" 1 hb install buildq
no "no program" test -e "$HOME/.local/bin/buildq"
pin_to "$one"
expect "install the pinned commit" 0 hb install buildq
no "it is the pinned one, not the newest" grep -q '# two' "$HOME/.local/bin/buildq"
pin_to "$two"
expect "install does not update" 0 hb install buildq
has "but it says that there is another version" "homebase update"
expect "update" 0 hb update
yes "the new commit is in" grep -q '# two' "$HOME/.local/bin/buildq"
expect "update again" 0 hb update
has "nothing to do" "Nothing changed."
expect "uninstall" 0 hb uninstall
yes "HOME is empty again" test "$(ls -A "$HOME")" = .standin-systemd

result
