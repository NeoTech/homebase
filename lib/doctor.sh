# shellcheck shell=bash
# homebase check and homebase doctor: they only look. Sourced by homebase.

FAULTS=0
row() { printf '%-5s %-9s %s\n' "$1" "$2" "$3"; }
good() { row ok "$1" "$2"; }
note() { row note "$1" "$2"; }
fault() { row FIX "$1" "$2"; FAULTS=$((FAULTS + 1)); }

need() { # PROGRAM WHAT-TO-DO
  local path
  if path=$(command -v "$1"); then good "$1" "$path"; else fault "$1" "missing: $2"; fi
}

machine() {
  local tmp=${TMPDIR:-/tmp}
  measure
  if [ "$DISK" -lt 20 ]; then
    fault machine "only $DISK GB free disk. One Rust project can need 10 to 50 GB for its build files"
  else
    good machine "$CPUS processors, $MEM GB memory, $DISK GB free disk"
  fi
  if user_systemd; then good systemd "your user has a systemd session"
  else fault systemd "no systemd session for this user: log in with ssh, not with su or sudo. See docs/troubleshooting.md"; fi
  if lingers; then good linger "your services start with the machine"
  else note linger "your services run only while you are logged in: loginctl enable-linger (or with sudo, and your user name)"; fi
  if [ "$ON_PATH" = 1 ]; then good PATH "$BIN is in it"
  else fault PATH "add this line to ~/.profile and log in again: export PATH=\"\$HOME/.local/bin:\$PATH\""; fi
  if [ "$(stat -f -c %T "$tmp" 2>/dev/null)" = tmpfs ]; then
    note tmp "$tmp is in memory. Large files there can fill it; the agents get a TMPDIR on the disk"
  fi
  if user_systemd && ! systemctl is-enabled --quiet fstrim.timer 2>/dev/null; then
    note fstrim "an SSD gets slow when many build files are deleted and it is not told: sudo systemctl enable --now fstrim.timer"
  fi
}

run_check() {
  machine
  need git "sudo apt install git"
  need curl "sudo apt install curl"
  need tmux "sudo apt install tmux"
  need cargo "it builds buildq and roost. See https://rustup.rs"
  need sccache "sudo apt install sccache (or: cargo install --locked sccache)"
  if command -v gh >/dev/null; then good gh "$(command -v gh)"
  else note gh "missing. Agents that work with GitHub want it: sudo apt install gh"; fi
  [ "$FAULTS" = 0 ]
}

run_doctor() {
  local home name any=0
  machine
  if command -v coor >/dev/null; then
    good coor "$(coor --version 2>&1 | head -n 1)"
    for home in "$HOME"/agents/*/coor; do
      [ -d "$home" ] || continue
      any=1 name=$(basename "$(dirname "$home")")
      if timeout 60 coor doctor --home "$home" >/dev/null 2>&1; then good coor "agent $name: the broker takes its token"
      else fault coor "agent $name: see coor doctor --home $home"; fi
    done
    [ "$any" = 1 ] || note coor "no agents in ~/agents: homebase workers"
  else note coor "not installed"; fi

  if command -v sccache >/dev/null; then
    if ! port_open; then fault sccache "no server runs: homebase install sccache"
    elif ! sccache_answers; then fault sccache "the server hangs, and builds stand still: systemctl --user restart sccache"
    elif ! active sccache; then fault sccache "the server is not from systemd, so a build may have started it. When no build runs: sccache --stop-server, then homebase install sccache"
    else good sccache "the server runs and answers"; fi
    if wrapper_set; then good sccache "cargo uses it"; else fault sccache "cargo does not use it: homebase install sccache"; fi
  else note sccache "not installed"; fi

  if command -v buildq >/dev/null; then
    if buildq --status >/dev/null 2>&1; then good buildq "$(buildq --status 2>/dev/null | head -n 1)"
    else fault buildq "see: buildq --status"; fi
  else note buildq "not installed"; fi

  if command -v roost >/dev/null; then
    if roost doctor >/dev/null 2>&1; then good roost "all sessions can start"; else fault roost "see: roost doctor"; fi
    if active roost.timer; then good roost "one look each minute"; else fault roost "the timer does not run: homebase install roost"; fi
  else note roost "not installed"; fi

  if [ "$FAULTS" = 0 ]; then echo "All is well."; else echo "$FAULTS to fix."; return 1; fi
}
