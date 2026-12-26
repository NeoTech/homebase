#!/usr/bin/env bash
# Runs homebase in a new container with real systemd, tmux, sccache, cargo, buildq and roost.
# Only coor and the agent are stand-ins. The container has no --privileged and no extra rights;
# it needs a Docker that knows the option `writable-cgroups` (tried with version 29).
# buildq and roost come from the file `versions`, or from HOMEBASE_SRC_BUILDQ and
# HOMEBASE_SRC_ROOST, folders of this machine.
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1
IMAGE=homebase-test NAME=homebase-test-$$
trap 'docker rm -f "$NAME" >/dev/null 2>&1' EXIT

docker build -q -t "$IMAGE" tests >/dev/null || exit 1
more=()
inside=(-e USER=dev -e HOME=/home/dev -e XDG_RUNTIME_DIR=/run/user/1000 -e HOMEBASE_SRC_COOR=/homebase/tests/standins)
for t in BUILDQ ROOST; do
  v=HOMEBASE_SRC_$t
  [ -n "${!v:-}" ] || continue
  more+=(-v "$(cd "${!v}" && pwd):/src/$t:ro")
  inside+=(-e "$v=/src/$t")
done
docker run -d --name "$NAME" --security-opt writable-cgroups=true --cgroupns private \
  --tmpfs /run --tmpfs /run/lock --cpus "${CPUS:-4}" --memory 6g -e CARGO_BUILD_JOBS=4 \
  -v "$PWD:/homebase:ro" ${more[@]+"${more[@]}"} "$IMAGE" >/dev/null ||
  { echo "The container does not start. Does this Docker know the option writable-cgroups?" >&2; exit 1; }

# As the start script does it, but not into the clone, which is read-only here.
docker exec "$NAME" sh -c 'CARGO_TARGET_DIR=/var/tmp/target sh /homebase/homebase --version &&
  install -m 755 /var/tmp/target/release/homebase /usr/local/bin/homebase' || exit 1
root() { docker exec "$NAME" "$@"; }
wait_for() { local i; for ((i = 0; i < 60; i++)); do ! "$@" >/dev/null 2>&1 || return 0; sleep 1; done; echo "timeout: $*" >&2; return 1; }
failed=0
part() { docker exec "${inside[@]}" -u dev -w /home/dev "$NAME" /homebase/tests/in-container.sh "$1" || failed=1; }

wait_for root systemctl show-environment || { root systemctl status; docker logs "$NAME"; exit 1; }
part without_systemd
root systemctl start user@1000
part install
root loginctl enable-linger dev
part agents
echo; echo "== The machine starts again"
docker restart "$NAME" >/dev/null
wait_for root systemctl is-active user@1000
part reboot
part uninstall
echo
if [ "$failed" = 0 ]; then echo "All parts passed."; else echo "Some parts failed."; fi
exit "$failed"
