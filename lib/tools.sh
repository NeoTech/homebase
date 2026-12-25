# shellcheck shell=bash
# Install, update and uninstall of the four tools. Sourced by homebase.

# shellcheck source=versions
. "$ROOT/versions"

local_source() { local v=HOMEBASE_SRC_${1^^}; echo "${!v:-}"; }

# The version that belongs in: the commit, or the local folder.
pin() {
  local src v=${1^^}_COMMIT
  src=$(local_source "$1")
  if [ -n "$src" ]; then echo "local:$src"; else echo "${!v}"; fi
}

# fetch TOOL: puts the finished program into $WORK/TOOL.
fetch() {
  local name=$1 src url commit
  work_folder || { bad "cannot make a work folder in ~/.cache"; return 1; }
  src=$(local_source "$name")
  if [ -n "$src" ]; then
    [ -d "$src" ] || { bad "$src is not a folder"; return 1; }
    if [ -f "$src/$name" ] && [ -x "$src/$name" ]; then
      cp "$src/$name" "$WORK/$name"
      return
    fi
  else
    url=${name^^}_URL commit=${name^^}_COMMIT src=$WORK/$name.src
    command -v git >/dev/null || { bad "git is missing"; return 1; }
    if ! { git init -q "$src" &&
      GIT_TERMINAL_PROMPT=0 git -C "$src" fetch -q --depth 1 "${!url}" "${!commit}" &&
      git -C "$src" -c advice.detachedHead=false checkout -q FETCH_HEAD &&
      [ "$(git -C "$src" rev-parse HEAD)" = "${!commit}" ]; }; then
      bad "cannot get commit ${!commit} from ${!url}"
      return 1
    fi
    if [ "$name" = coor ]; then
      # The installer of coor takes the release and checks its sha256.
      TMPDIR=$WORK sh "$src/scripts/install.sh" "$COOR_TAG" "$WORK/coor" >"$WORK/log" 2>&1 && return
      cat "$WORK/log" >&2
      bad "the installer of coor did not end well"
      return 1
    fi
  fi
  command -v cargo >/dev/null || { bad "cargo is missing, it builds $name. See https://rustup.rs"; return 1; }
  echo "        building $name, this takes some minutes"
  if TMPDIR=$WORK nice cargo build --quiet --release --locked --manifest-path "$src/Cargo.toml" \
    -p "$name" --target-dir "$WORK/target"; then
    mv "$WORK/target/release/$name" "$WORK/$name"
  else
    bad "$name could not be built"
    return 1
  fi
}

# place TOOL FILE PIN: a new program goes in with a rename, so a running one is not hurt.
place() {
  local to=$BIN/$1
  if make_dirs "$BIN" && install -m 755 "$2" "$to.new" && mv "$to.new" "$to" &&
    record "$1" "$to" && mkdir -p "$STATE/pins" && echo "$3" >"$STATE/pins/$1"; then
    return 0
  fi
  bad "cannot write $to"
  return 1
}

install_program() {
  local name=$1 path
  if path=$(command -v "$name"); then
    if [ "$path" != "$BIN/$name" ] || ! mine "$path"; then
      ok "$path is yours; not changed"
    elif [ "$(cat "$STATE/pins/$name")" = "$(pin "$name")" ]; then
      ok "$path"
    else
      ok "$path (another version than in the file versions; see: homebase update)"
    fi
    return 0
  fi
  if [ -e "$BIN/$name" ] || [ -L "$BIN/$name" ]; then
    bad "$BIN/$name is there, but it is no program. Look at it and move it away"
    return 1
  fi
  change "install $name ($(pin "$name")) as $BIN/$name" || return 0
  fetch "$name" && place "$name" "$WORK/$name" "$(pin "$name")"
}

install_coor() {
  install_program coor || return 1
  [ -f "$HOME/.coor/config.toml" ] ||
    todo "connect to a broker: coor join OWNER/REPOSITORY --interactive. For a new broker: docs/broker.md"
}

port() { echo "${SCCACHE_SERVER_PORT:-4226}"; }
port_open() { (: <"/dev/tcp/127.0.0.1/$(port)") 2>/dev/null; }
# Ask only when a server is there: without one, some versions of sccache start it.
sccache_answers() { port_open && timeout 10 sccache --show-stats >/dev/null 2>&1; }

wrapper_set() {
  local dir=${CARGO_HOME:-$HOME/.cargo}
  [[ "${RUSTC_WRAPPER:-}" == *sccache ]] ||
    grep -Eqs '^[[:space:]]*(build\.)?rustc-wrapper[[:space:]]*=.*sccache' "$dir/config.toml" "$dir/config"
}

install_sccache() {
  local path gb result i dir=${CARGO_HOME:-$HOME/.cargo}
  if ! path=$(command -v sccache); then
    todo "sccache is missing: sudo apt install sccache (or: cargo install --locked sccache). Then run this again"
    return 1
  fi
  ok "$path"
  if ! user_systemd; then
    todo "there is no systemd for this user; the sccache server needs it. See docs/troubleshooting.md"
    return 1
  fi
  measure
  gb=$(between $((DISK / 10)) 5 100)
  put sccache "$HOME/.config/sccache/config" keep \
    "$(fill sccache.config "HOME=$HOME" "GB=$gb" "BYTES=$((gb * 1073741824))")"
  [ $? != 1 ] || return 1

  local before=$CHANGES
  put sccache "$UNITS/sccache.service" refresh \
    "$(fill sccache.service "HOME=$HOME" "PATH=$HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin" "PORT=$(port)" "SCCACHE=$path")"
  result=$?
  [ $result != 1 ] || return 1
  if active sccache; then
    ok "the sccache server runs"
    [ "$CHANGES" = "$before" ] || todo "when no build runs: systemctl --user daemon-reload && systemctl --user restart sccache"
  elif port_open; then
    todo "a sccache server runs that is not from systemd. When no build runs: sccache --stop-server. Then run this again"
    return 1
  elif change "start the sccache server, now and after each start of the machine"; then
    systemctl --user daemon-reload && systemctl --user enable --now --quiet sccache ||
      { bad "systemd did not start it. See: systemctl --user status sccache"; return 1; }
    for ((i = 0; i < 20; i++)); do
      ! sccache_answers || break
      sleep 0.5
    done
  fi
  if [ "$DRY" = 0 ] && ! sccache_answers; then
    bad "the sccache server gives no answer. See: journalctl --user -u sccache"
    return 1
  fi

  if wrapper_set; then
    ok "cargo uses sccache"
  elif [ -e "$dir/config" ] || ! put sccache "$dir/config.toml" keep "$(fill cargo.toml)"; then
    todo "add these lines to your cargo settings in $dir:"
    grep -v '^#' "$ROOT/settings/cargo.toml"
  fi
}

install_buildq() {
  local threads runs
  install_program buildq || return 1
  measure
  threads=$(between $((MEM / 2)) 1 "$CPUS")
  runs=$(between $((threads / 4)) 2 8)
  runs=$(between $((DISK / 50)) 1 "$runs")
  runs=$(between "$runs" 1 "$threads")
  put buildq "${XDG_CONFIG_HOME:-$HOME/.config}/buildq/config" keep \
    "$(fill buildq.config "CPUS=$CPUS" "MEM=$MEM" "DISK=$DISK" "THREADS=$threads" "RUNS=$runs")"
  [ $? != 1 ]
}

install_roost() {
  install_program roost || return 1
  command -v tmux >/dev/null || { todo "tmux is missing: sudo apt install tmux"; return 1; }
  if ! user_systemd; then
    todo "there is no systemd for this user. Let 'roost watch' run in a terminal, or see docs/troubleshooting.md"
    return 1
  fi
  if lingers; then
    ok "your services start with the machine (linger)"
  elif change "let your services start with the machine: loginctl enable-linger"; then
    loginctl --no-ask-password enable-linger 2>/dev/null && lingers ||
      todo "this needs root, or roost and sccache start only when you log in: sudo loginctl enable-linger $(id -un)"
  fi
  if [ ! -f "$HOME/.config/roost/config.toml" ]; then
    todo "roost knows no session yet. Make agents (homebase workers), or 'roost init' for sessions that run now. Then: homebase install roost"
  elif systemctl --user is-enabled --quiet roost.timer 2>/dev/null; then
    ok "roost looks at the sessions each minute"
  elif change "start roost: one look at the sessions each minute"; then
    if ! roost doctor >"$STATE/roost.log" 2>&1; then
      cat "$STATE/roost.log"
      rm -f "$STATE/roost.log"
      todo "first mend what 'roost doctor' names above. Then: homebase install roost"
      return 1
    fi
    rm -f "$STATE/roost.log"
    roost install >/dev/null || { bad "roost install"; return 1; }
    mkdir -p "$STATE/pins" && : >"$STATE/pins/roost-timer"
  fi
}

update_tool() {
  local name=$1 to=$BIN/$1 old
  if [ "$name" = sccache ]; then
    return 0 # It comes from your system, with its updates.
  fi
  if ! unchanged "$to"; then
    [ ! -e "$to" ] || ok "$to is yours; not changed"
    return 0
  fi
  old=$(cat "$STATE/pins/$name")
  if [ "$old" = "$(pin "$name")" ] && [ -z "$(local_source "$name")" ]; then
    ok "$name is up to date"
    return 0
  fi
  if [ "$name" = buildq ] && buildq --status 2>/dev/null | grep -Eq '^running +[1-9]'; then
    todo "builds run now. Update buildq later: homebase update buildq"
    return 1
  fi
  change "update $name: $old -> $(pin "$name")" || return 0
  fetch "$name" || return 1
  if cmp -s "$WORK/$name" "$to"; then ok "$name is the same program"; return 0; fi
  mkdir -p "$STATE/previous" && cp -p "$to" "$STATE/previous/$name" && echo "$old" >"$STATE/previous/$name.pin" &&
    place "$name" "$WORK/$name" "$(pin "$name")" || return 1
  after_new_program "$name"
}

go_back() {
  local name=$1 to=$BIN/$1 old=$STATE/previous/$1 now
  [ -f "$old" ] || { bad "there is no version before for $name"; return 1; }
  unchanged "$to" || { bad "$to is not from homebase; not changed"; return 1; }
  now=$(cat "$STATE/pins/$name")
  change "back: $name $now -> $(cat "$old.pin")" || return 0
  work_folder && cp -p "$to" "$WORK/now" && place "$name" "$old" "$(cat "$old.pin")" &&
    mv "$WORK/now" "$old" && echo "$now" >"$old.pin" && after_new_program "$name"
}

after_new_program() {
  [ "$1" != coor ] ||
    todo "a session takes the new coor when it starts again. For one after the other: roost restart NAME (it waits until the session is not busy)"
}

uninstall_tool() {
  local name=$1 file failed=0
  if [ "$name" = roost ] && [ -f "$STATE/pins/roost-timer" ] && change "stop the timer of roost"; then
    roost uninstall >/dev/null || { bad "roost uninstall"; return 1; }
    rm -f "$STATE/pins/roost-timer"
  fi
  if [ "$name" = sccache ] && unchanged "$UNITS/sccache.service" && change "stop the sccache server"; then
    systemctl --user disable --now --quiet sccache || bad "systemd did not stop sccache"
  fi
  [ -f "$STATE/files" ] || return 0
  while read -r file; do
    if [ ! -e "$file" ]; then
      [ "$DRY" = 1 ] || forget "$file"
    elif ! unchanged "$file"; then
      ok "$file was changed by you; it stays"
      [ "$DRY" = 1 ] || forget "$file"
    elif change "remove $file"; then
      if rm "$file"; then forget "$file"; else failed=1; fi
    fi
  done < <(T=$name awk '$1 == ENVIRON["T"] { sub(/^[^ ]+ [^ ]+ /, ""); print }' "$STATE/files")
  [ "$DRY" = 1 ] || rm -f "$STATE/pins/$name" "$STATE/previous/$name" "$STATE/previous/$name.pin"
  if [ "$name" = sccache ] && [ "$DRY" = 0 ] && user_systemd; then systemctl --user daemon-reload; fi
  return "$failed"
}

# When nothing is left: the folders that homebase made, if they are empty, and the records.
after_uninstall() {
  local dirs dir
  [ "$DRY" = 0 ] && [ -d "$STATE" ] && [ ! -s "$STATE/files" ] || return 0
  dirs=$(sort -ru "$STATE/dirs" 2>/dev/null) # a folder comes after the folders in it
  rm -rf "$STATE"
  while read -r dir; do
    [ ! -d "$dir" ] || rmdir "$dir" 2>/dev/null
  done <<<"$dirs"
  echo "Not removed: ~/agents with the logins of your agents, the cache ~/.cache/sccache, and linger. See docs/removal.md"
}
