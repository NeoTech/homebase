# A small server with systemd, for tests/container.sh.
FROM rust:1-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    systemd systemd-sysv dbus-user-session libpam-systemd tmux git curl procps python3 sccache \
  && systemctl mask tmp.mount \
  && useradd -m -s /bin/bash -u 1000 dev \
  && ln -s /homebase/tests/standins/claude /usr/local/bin/claude
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
