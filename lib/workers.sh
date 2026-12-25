# shellcheck shell=bash
# homebase workers: agents with their own folder, coor home and token. Sourced by homebase.

run_workers() {
  local tool=claude role=worker repo='' admin='' names=() name failed=0 seen=' '
  while [ $# -gt 0 ]; do
    case $1 in
      --tool | --role | --repo | --admin-home)
        [ $# -gt 1 ] || die "$1 needs a value"
        case $1 in --tool) tool=$2 ;; --role) role=$2 ;; --repo) repo=$2 ;; *) admin=$2 ;; esac
        shift ;;
      -*) die "there is no option $1" ;;
      *) names+=("$1") ;;
    esac
    shift
  done
  [[ "$tool" =~ ^[a-z][a-z0-9-]*$ ]] || die "'$tool' is no name of an agent program"
  case $role in reader | sender | worker) ;; *) die "the role is reader, sender or worker. An admin login is never for an agent" ;; esac
  if [ -n "$admin" ] && [ ! -d "$admin" ]; then die "$admin is not a folder"; fi
  if [ ${#names[@]} = 0 ]; then
    [ -t 0 ] || die "name the agents: homebase workers anna ben"
    read -rp "Names of the agents, with spaces between them: " -a names
    [ ${#names[@]} -gt 0 ] || die "no names"
  fi
  for name in "${names[@]}"; do
    [[ "$name" =~ ^[a-z0-9][a-z0-9-]{0,30}$ ]] || die "'$name': a name has small letters, digits and '-'"
    [[ "$seen" != *" $name "* ]] || die "the name '$name' is there two times"
    seen+="$name "
  done
  command -v coor >/dev/null || { bad "coor is missing: homebase install coor"; return 1; }
  for name in "${names[@]}"; do
    head_line "$name"
    make_worker "$name" "$tool" "$role" "$repo" "$admin" || failed=1
  done
  echo "Next: start each new agent once by hand, for example ~/agents/${names[0]}/start.sh. Log in,"
  echo "answer its first questions and end it. Then: homebase install roost"
  return "$failed"
}

make_worker() {
  local name=$1 tool=$2 role=$3 repo=$4 admin=$5 folder=$HOME/agents/$1 dir block config
  local args=("$name" --mode wrap --tool "$tool" --role "$role")
  [ -z "$repo" ] || args+=(--repo "$repo")
  if [ -d "$folder" ] && coor agent new "${args[@]}" --check >/dev/null 2>&1; then
    ok "$folder"
  elif change "make the agent $name in $folder"; then
    if [ -n "$admin" ] && [ ! -s "$folder/coor/credentials" ]; then
      # The token goes from file to file: never on the screen or on a command line.
      work_folder || return 1
      coor token issue "$name" --role "$role" --out "$WORK/$name.token" --home "$admin" ||
        { bad "coor made no token for $name"; return 1; }
      args+=(--token-file "$WORK/$name.token")
    fi
    if ! coor agent new "${args[@]}"; then
      bad "coor could not finish $name. Mend what it says and run this again"
      [ -z "$admin" ] || [ -s "$folder/coor/credentials" ] ||
        todo "a token was made that nobody has: coor token list --home $admin, then coor token revoke ID --home $admin"
      return 1
    fi
  fi

  # Claude Code also reads the CLAUDE.md of the folders above its own.
  if [ "$tool" = claude ] && command -v buildq >/dev/null; then
    put buildq "$folder/CLAUDE.md" keep "$(fill agent-rules.md)"
    [ $? != 1 ] || return 1
  fi

  command -v roost >/dev/null || return 0
  config=$HOME/.config/roost/config.toml
  if grep -Eqs "^[[:space:]]*name[[:space:]]*=[[:space:]]*\"$name\"" "$config"; then
    ok "roost knows $name"
    return 0
  fi
  for dir in "$folder"/*/.git; do [ ! -e "$dir" ] || break; done
  dir=${dir%/.git}
  if [ ! -d "$dir" ]; then
    if [ "$DRY" = 1 ]; then change "add $name to $config"; return 0; fi
    bad "there is no clone in $folder"
    return 1
  fi
  block=$(fill roost-session.toml "HOME=$HOME" "NAME=$name" "TOOL=$tool" "DIR=$dir")
  if [ -e "$config" ]; then block=$(cat "$config")$'\n'$block; else block=$(fill roost.toml)$'\n'$block; fi
  put roost "$config" refresh "$block"
  case $? in
    1) return 1 ;;
    2) todo "add these lines to $config:"
      fill roost-session.toml "HOME=$HOME" "NAME=$name" "TOOL=$tool" "DIR=$dir" ;;
  esac
}
