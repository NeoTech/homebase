# homebase

Makes one Linux server ready for several coding agents.

You have a server and want three, five or ten coding agents (Claude Code, Codex or others) to
work on it side by side. Then you need more than the agents: they must hear of each other, not
build all at once, not compile the same thing again and again, and come back after a crash.
homebase sets up four tools for that:

| Tool | What it does |
|---|---|
| [coor](https://github.com/NeoTech/agent-swarm) | messages, claims and queues between agents, over a broker in your own Cloudflare account |
| [sccache](https://github.com/mozilla/sccache) | keeps compiled Rust code, for all agents together |
| [buildq](https://github.com/NeoTech/buildq) | one queue and one pool of threads for all builds |
| [roost](https://github.com/NeoTech/roost) | brings agent sessions back after a crash or a reboot |

You can leave out each of them. homebase holds only settings, scripts and instructions. It has
no copy of the tools, and it needs no root.

## Quick start

You need a Linux with systemd, a normal user account for the agents, and Rust
([rustup.rs](https://rustup.rs)). Log in with ssh as that user.

    git clone https://github.com/NeoTech/homebase
    cd homebase
    ./homebase check                       what is missing? It names the commands
    ./homebase install --check             what would change? It changes nothing
    ./homebase install

**Connect to a broker.** If your team has one:

    coor join OWNER/REPOSITORY --interactive

If not, make one first: [docs/broker.md](docs/broker.md). It takes about 15 steps, one time.

**Make the agents.** Each gets a folder in `~/agents`, a clone of the repository, and a login
of its own on the broker:

    ./homebase workers anna ben

**Start each agent once by hand.** Log in, answer its first questions, and end it:

    ~/agents/anna/start.sh

**Let roost look after them:**

    ./homebase install roost
    ./homebase doctor
    tmux attach -t main

In tmux, `Ctrl-b w` shows the agents and `Ctrl-b d` leaves them alone again.

If `install` says that a step needs root, do it: without linger, nothing starts after a reboot.
Then try a reboot: [docs/reboot-test.md](docs/reboot-test.md).

## Only a part

    ./homebase install roost               only the session keeper
    ./homebase install sccache buildq      only for builds

## Commands

`./homebase --help` shows all of them.

| Command | What it does |
|---|---|
| `check` | what the machine has and what is missing |
| `install [TOOL...]` | puts in what is missing |
| `workers [NAME...]` | makes agents |
| `doctor` | one line for each part: `ok`, `note`, or `FIX` with what to do |
| `update [TOOL...]`, `update --back TOOL` | the versions of the file [versions](versions), or the one before |
| `uninstall [TOOL...]` | takes it out again |

- **Run it again** when you like. Each step looks first and does only what is missing.
- **`--check`** goes with `install`, `workers`, `update` and `uninstall`. It changes nothing.
- **Your files stay.** homebase never writes over a file that is yours or that you changed. It
  shows you the lines to add. `uninstall` removes only files that homebase wrote and that nobody
  changed since.
- The exit code is 0 when all is done, 1 when something is left to do, 2 for a wrong command.

To update: `git pull` in this folder, then `./homebase update --check` and `./homebase update`.
If you have your own broker, update that one first ([how](docs/broker.md#update)).

## What it writes

| Path | What |
|---|---|
| `~/.local/bin/` | `coor`, `buildq`, `roost` |
| `~/.config/sccache/config`, `~/.config/buildq/config`, `~/.config/roost/config.toml` | settings; yours from then on |
| `~/.config/systemd/user/` | the sccache server and the timer of roost |
| `~/.cargo/config.toml` | cargo uses sccache; only if you have no such file |
| `~/agents/NAME/` | the agents |
| `~/.local/state/homebase/` | the list of what it wrote, and the programs before an update |

## More

- [Your own broker on Cloudflare](docs/broker.md)
- [Agents, tokens and roles](docs/agents.md)
- [Limits for small and big machines](docs/limits.md)
- [Reboot test](docs/reboot-test.md)
- [What goes wrong, and what to do](docs/troubleshooting.md)
- [Take it out again](docs/removal.md)
- [Why it works as it does](DESIGN.md)

## Licence

Apache 2.0, see [LICENSE](LICENSE). The tools have their own licences.
