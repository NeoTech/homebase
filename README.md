# homebase

Makes one Linux server ready for several coding agents.

You have a server and want three, five or ten coding agents (Claude Code or Codex) to work on it
side by side. Then you need more than the agents: they must hear of each other, not build all at
once, not compile the same thing again and again, and come back after a crash. homebase sets up
four tools for that, and one folder and one login for each agent:

| Tool | What it does | Version that homebase puts in |
|---|---|---|
| [coor](https://github.com/NeoTech/agent-swarm) | messages, claims and queues between agents, over a broker in your own Cloudflare account | release `v0.1.25` |
| [sccache](https://github.com/mozilla/sccache) | keeps compiled Rust code, for all agents together | that of your system |
| [buildq](https://github.com/NeoTech/buildq) | one queue and one pool of threads for all builds | release `v0.2.1` |
| [roost](https://github.com/NeoTech/roost) | brings agent sessions back after a crash or a reboot | release `v0.3.0` |

The releases and their commits are in the file [versions](versions). You can leave out each of the tools. homebase
has no copy of them, and it never runs a step that needs root: it shows you the command.

## Install

You need a Linux with systemd and a normal user account for the agents (not root). Log in with ssh
as that user, not with `su`. On an x86-64 processor:

    sudo apt install git curl tmux sccache
    f=homebase-linux-x86_64
    u=https://github.com/NeoTech/homebase/releases/latest/download
    curl -fLO "$u/$f" -fLO "$u/SHA256SUMS"
    sha256sum --ignore-missing -c SHA256SUMS && install -D "$f" ~/.local/bin/homebase
    ~/.local/bin/homebase

The other files are `homebase-linux-arm64`, `homebase-macos-arm64` (Apple Silicon) and
`homebase-windows-x86_64.exe`. homebase takes coor, buildq and roost from their releases too, and
checks the sha256 of each file. So you need no Rust, but on a system without a finished program, such
as a Mac with an Intel processor, homebase builds buildq with it.

Or build homebase yourself, with Rust 1.89 or later ([rustup.rs](https://rustup.rs)) and a C linker:
`cargo install --locked --git https://github.com/NeoTech/homebase`. Or from a clone, where the first
start builds the program:

    git clone https://github.com/NeoTech/homebase
    cd homebase
    ./homebase

`homebase` without arguments asks you one thing after the other. Nothing changes before you say yes
to the full list of changes. You can stop with `q` at each question and start it again later: it
goes on with what is left. **[The first run, step by step](docs/first-run.md)** shows each question.

## With commands

Each step of the guide is also a command, for scripts and for agents:

    homebase check                              what is there, what is missing
    homebase setup --repo OWNER/NAME --workers anna,ben --profile claude --dry-run
    homebase setup --repo OWNER/NAME --workers anna,ben --profile claude

| Command | What it does |
|---|---|
| `check [--json]` | programs, services and workers, one line each |
| `doctor [--json]` | the same without the programs that an install needs |
| `setup` | tools and workers in one go |
| `install [TOOL...]` | puts in what is missing |
| `worker add`, `change`, `remove`, `list` | the agents: [docs/agents.md](docs/agents.md) |
| `profile set`, `list` | kinds of agents: a login, a model server of your own, Codex |
| `login [NAME...]` | the steps that only a person can do, one by one |
| `update [TOOL...]`, `update --back TOOL` | the versions that this homebase knows, or the one before |
| `self-update [--check]` | the newest release of homebase itself |
| `remove [TOOL...]` | takes out what homebase put in, and nothing else |

`homebase --help` shows all options. The most useful ones:

- `--dry-run` only says what would change. It works with each command that changes something.
- `--yes` does not ask before the changes. Without a terminal, homebase never asks.
- `--edit-mine` adds lines also to settings that are yours, and keeps a dated copy next to them.

The exit code is 0 when all is done, 1 when something is left to do, 2 for a wrong command.

Only a part of the tools:

    homebase install roost                      only the session keeper
    homebase install sccache buildq             only for builds

## What it never does

- **It never writes over a file that is yours** or that you changed. It shows you the lines to add.
- **It never shows a secret.** A key is typed hidden or read from a file, and goes only into a
  private file (mode 0600). There is no option that takes one.
- **It never ends a session or a build that runs.** They go on with the old program after an update.
- **It never deletes** a work folder, a login or a conversation, also not with `remove`.

## What it writes

| Path | What |
|---|---|
| `~/.local/bin/` | `coor`, `buildq`, `roost` |
| `~/.config/sccache/config`, `~/.config/buildq/config` | settings; yours from then on |
| `~/.config/roost/config.toml` | the workers and their profiles |
| `~/.config/roost/PROFILE.env` | address and key of a model server, private |
| `~/.config/systemd/user/` | the sccache server, and the timer of roost |
| `~/.cargo/config.toml` | cargo uses sccache |
| `~/agents/NAME/` | one folder for each agent |
| `~/.local/state/homebase/` | the list of what it wrote, the versions, the programs before an update |

## Update

    homebase self-update
    homebase update --dry-run
    homebase update

A homebase knows one version of each tool, so homebase itself comes first. A tool that updated
itself to a later one (`buildq self-update`, `roost self-update`) stays. In a clone, use `git pull` in
place of the first line; a homebase before 0.4.0 has no `self-update`: [install](#install) it again. If you have your own broker, read
[how to update it](docs/broker.md#update). `homebase update --back TOOL` brings back the version
before. More in [Update and undo](docs/removal.md).

## Other systems

| | Linux with systemd | macOS | Windows |
|---|---|---|---|
| homebase | all of it | `check`, `install` of coor and buildq, the cargo setting for sccache | the same as on macOS, without workers; made for MSYS2 |
| Sessions come back by themselves | yes | no: roost runs on Linux only | no |

What to do there: [macOS and Windows](docs/systems.md).

## What was not tested

The automatic tests use stand-ins for coor, the agents and Cloudflare. One of them runs the real
systemd, sccache, buildq and roost in a container, with a restart of the container as a reboot.
Nobody has tried these with homebase yet:

- a new broker on a real Cloudflare account, and the sign-in with GitHub at a real broker
- the first start of the real Claude Code and the real Codex
- a real model server
- a Linux other than Debian and Ubuntu; the hints name `apt`
- workers on macOS
- Windows other than Windows Server 2025, and an update of a tool there while it runs

If one of them does not work for you, please [open an issue](https://github.com/NeoTech/homebase/issues).

## More

- [The first run, step by step](docs/first-run.md)
- [Your own broker on Cloudflare](docs/broker.md)
- [Agents, profiles and tokens](docs/agents.md)
- [Services, timers and linger](docs/services.md)
- [Limits for small and big machines](docs/limits.md)
- [Reboot test](docs/reboot-test.md)
- [Update and undo](docs/removal.md)
- [macOS and Windows](docs/systems.md)
- [What goes wrong, and what to do](docs/troubleshooting.md)
- [Why it works as it does](DESIGN.md)

## Licence

Apache 2.0, see [LICENSE](LICENSE). The tools have their own licences.
