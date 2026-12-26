#!/usr/bin/env bash
# The parts of tests/container.sh that run inside the container.
set -uo pipefail
[ "$(id -un)" = dev ] && [ -d /homebase ] || { echo "Only for the test container." >&2; exit 1; }
unset CARGO_HOME
export PATH=$HOME/.local/bin:$PATH
OUT=/var/tmp/homebase-test.out # not in HOME: the tests compare what is there
# shellcheck source=tests/lib.sh
. /homebase/tests/lib.sh
hb() { homebase "$@"; } # built into /usr/local/bin by tests/container.sh
starts() { cat "$HOME/agent-starts" 2>/dev/null | wc -l; }
agents() { pgrep -u dev -fc '^(/usr/bin/env )?bash [^ ]*/claude'; }
wait_until() { # SECONDS COMMAND...
  local end=$((SECONDS + $1)); shift
  until "$@"; do [ $SECONDS -lt $end ] || return 1; sleep 1; done
}
running() { [ "$(agents)" = "$1" ]; }

part_without_systemd() {
  expect "check sees that there is no systemd session" 1 hb check
  has "it names it" "wrong   systemd"
  expect "sccache does not go in" 1 hb install sccache
  no "and nothing is written" test -e "$HOME/.config"
}

part_install() {
  mkdir -p "$HOME/.local/bin" # so that the search path is right
  expect "check: all is there" 0 hb check
  snapshot "$HOME" >"$OUT.before"
  expect "install --check" 0 hb install --check
  same "it changes nothing" "$OUT.before"
  expect "install" 0 hb install
  sed 's/^/        /' "$OUT"
  has "it asks for the one step that needs root" "sudo loginctl enable-linger dev"
  yes "systemd runs sccache" systemctl --user is-active --quiet sccache
  server=$(systemctl --user show -p MainPID --value sccache)
  yes "its environment is clean" test "$(tr '\0' '\n' <"/proc/$server/environ" | cut -d= -f1 | sort | tr '\n' ' ')" = \
    "HOME PATH SCCACHE_CONF SCCACHE_IDLE_TIMEOUT SCCACHE_NO_DAEMON SCCACHE_SERVER_PORT SCCACHE_START_SERVER TMPDIR "
  snapshot "$HOME" >"$OUT.before"
  expect "install again" 0 hb install buildq sccache coor
  has "nothing to do" "Nothing changed."
  same "it changes nothing" "$OUT.before"

  cargo new --quiet --lib "$HOME/demo" --vcs none
  expect "a build with buildq" 0 buildq cargo build --release --manifest-path "$HOME/demo/Cargo.toml"
  rm -rf "$HOME/demo/target"
  expect "the same build again" 0 buildq cargo build --release --manifest-path "$HOME/demo/Cargo.toml"
  sccache --show-stats >"$OUT"
  yes "the second one came from the cache" grep -Eq '^Cache hits +[1-9]' "$OUT"
  yes "it is still the server of systemd" test "$server" = "$(systemctl --user show -p MainPID --value sccache)"

  kill -STOP "$server"
  hb doctor >"$OUT" 2>&1
  has "doctor sees a server that hangs" "the server hangs"
  kill -CONT "$server"
  kill -KILL "$server"
  yes "systemd starts a dead server again" wait_until 20 sccache_ok
}
sccache_ok() { (: </dev/tcp/127.0.0.1/4226) 2>/dev/null; }

part_agents() {
  mkdir -m 700 "$HOME/admin" && (umask 077; echo 'admin_secret = "x"' >"$HOME/admin/credentials")
  git init -q -b main "$HOME/project"
  git -C "$HOME/project" -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m one
  expect "two agents" 0 hb worker add --profile claude --repo "$HOME/project" --admin-home "$HOME/admin" anna ben
  yes "each has its clone" test -d "$HOME/agents/ben/project/.git"
  expect "again" 0 hb worker add --admin-home "$HOME/admin" anna ben
  has "nothing to do" "Nothing changed."
  expect "roost starts" 0 hb install roost
  yes "it starts both agents in tmux" wait_until 240 running 2
  yes "with a TMPDIR of their own" grep -q "TMPDIR=$HOME/agents/anna/tmp" "$HOME/agent-starts"
  expect "doctor: all is well" 0 hb doctor
  sed 's/^/        /' "$OUT"
  pkill -KILL -u dev -f 'coor wrap --home [^ ]*/anna/'
  pkill -KILL -u dev -of '/claude$'
  yes "one agent is dead" wait_until 5 running 1
  yes "roost brings it back" wait_until 240 running 2
  starts >"$HOME/starts"
}

part_reboot() {
  yes "sccache runs again" wait_until 30 systemctl --user is-active --quiet sccache
  yes "the timer runs again" systemctl --user is-active --quiet roost.timer
  yes "both agents run again" wait_until 300 running 2
  yes "they were started, not left over" test "$(starts)" -gt "$(cat "$HOME/starts")"
  expect "install again" 0 hb install
  has "nothing to do" "Nothing changed."
}

part_uninstall() {
  echo mine >"$HOME/.config/mine"
  expect "uninstall --check" 0 hb uninstall --check
  expect "uninstall" 0 hb uninstall
  sed 's/^/        /' "$OUT"
  no "sccache is off" systemctl --user is-active --quiet sccache
  no "the timer is off" systemctl --user is-active --quiet roost.timer
  yes "the sessions run on" running 2
  yes "no program and no unit is left" test -z "$(find "$HOME/.local/bin" "$HOME/.config/systemd" -type f 2>/dev/null)"
  yes "a file of the user stays" test -s "$HOME/.config/mine"
  yes "the logins of the agents stay" test -s "$HOME/agents/ben/coor/credentials"
}

echo; echo "== $1"
"part_$1"
rm -f "$OUT" "$OUT".*
[ "$FAILS" = 0 ]
