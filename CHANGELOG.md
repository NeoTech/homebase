# Changelog

## 0.4.0

No Rust needed, and homebase updates itself.

- `install` and `update` take buildq and roost from their releases and check the sha256. Rust builds them
  only where a release has no program for the system.
- `homebase self-update` puts in the newest release of homebase; with `--check` it only looks. From an
  older homebase, download this version once.
- A tool that updated itself (`buildq self-update`, `roost self-update`) is no longer taken for a change by
  you, and `update` never puts an older version in its place.
- `update` does not wait for builds any more. They go on with the old buildq.
- buildq 0.2.1 and roost 0.3.0.
- No finished program for a Mac with an Intel processor any more: build homebase there with cargo.

## 0.3.0

Programs to download, and a first part for Windows.

- Each release has homebase ready to run for Linux (x86-64, ARM), macOS (Intel, Apple Silicon) and
  Windows (x86-64), with a list of sha256 sums. Installing homebase itself needs no Rust any more;
  it still builds buildq and roost with Rust.
- Windows, made for a shell of MSYS2: `check`, `install`, `update` and `remove` for coor, sccache and
  buildq. Workers, logins, services and roost do not work there yet, and homebase says so.
- On macOS and Windows, `check` does not ask for tmux any more: only roost needs it.

## 0.2.0

homebase is a program now, not a set of scripts.

- `homebase` without arguments asks, shows the full list of changes, and asks once before it does
  them. It goes on where it stopped, and takes you through the logins.
- `setup`, `worker add|change|remove|list`, `profile set|list`, `login`, `remove`, and
  `check --json`. The names of 0.1 work as before: `workers`, `doctor`, `uninstall`, `--check`.
- Profiles for agents: Claude Code with a login, Claude Code with your own model server, Codex, and a
  coordinator. They need roost 0.2.0 or later.
- One base repository for the machine. A worker can have its own, or none.
- `--edit-mine` adds lines to settings that are yours, and keeps a dated copy.
- `check` now shows programs, services and workers together, and says `missing`, `old` or `wrong` in
  place of `FIX`.
- buildq also on macOS.
- The first settings of buildq have the brake for a hot drive (`disk_temp_high`, `disk_temp_low`), on
  Linux.
- `./homebase` in a clone builds the program and starts it.
- New guides: the first run step by step, services and timers, macOS and Windows. The others are
  rewritten for the program.
- What the scripts of 0.1 set up is recognised and stays as it is.

## 0.1.0

The first version.

- `check`, `install`, `workers`, `doctor`, `update`, `uninstall`, and `--check` to only look.
- Sets up coor, sccache, buildq and roost for one user on Linux with systemd.
- Guides: a broker on Cloudflare, agents and tokens, limits, reboot test, faults, removal.
