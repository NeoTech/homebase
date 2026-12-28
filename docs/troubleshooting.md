# What goes wrong, and what to do

Begin with `homebase check`. It has one line for each part, and names the next step:

| Word | What it means |
|---|---|
| `ok` | good |
| `note` | works, but read it |
| `missing` | not there. A tool that you do not want can stay missing |
| `old` | there is a newer version |
| `wrong` | mend this |

At the end it says `All is well.` or how many things there are to fix. In the output of a command,
`TO DO` is something for you, and `FAILED` says why a step did not work. All commands can run again:
they do only what is missing.

## `homebase`, `coor` or `roost`: command not found

- They are in `~/.local/bin`. Add this line to `~/.profile` and log in again:

      export PATH="$HOME/.local/bin:$PATH"

- A `homebase` that cargo installed is in `~/.cargo/bin`.

## `do not run homebase as root`

Use the account in which the agents run. homebase shows the few steps that need root.

## There is no systemd for this user

- You came with `su` or `sudo -u`. Log in with ssh, or use `sudo machinectl shell USER@`.
- In a container there is often no systemd. Then use only coor and buildq, and `roost watch` in a
  terminal.

## Nothing runs after a reboot until I log in

Linger is off: `sudo loginctl enable-linger USER`. [What linger is](services.md#linger).

## The install of coor stops

With `gh` 2.49 or later on the machine, coor also checks who built its program ("attestation"), and
`gh` wants a login for that: `gh auth login`. Then run `homebase install coor` again. The deploy of a
new broker needs the same.

## `it is not installed`: a file does not have its sha256

The download is not the file of the release. Try again; if it stays so, please
[open an issue](https://github.com/NeoTech/homebase/issues). homebase changed nothing.

## cargo cannot build homebase, buildq or roost

Only a system without a finished program needs cargo, or a homebase that you build yourself. It needs Rust 1.89 or later (`rustup update`) and a C linker (`sudo apt install build-essential`).

## All builds stand still, and the machine has nothing to do

The sccache server hangs: many builds run, but there is almost no load. `homebase check` says
`the server hangs, and builds stand still`.

    systemctl --user restart sccache

Builds that run at that moment can fail; start them again. The usual reason is a server that was
started by a build. It keeps the variables of that build, and a pipe to share threads that nobody
fills any more. For that reason homebase runs the server with systemd and a clean environment.

- Do not run `sccache --start-server` by hand.
- Do not run `sccache --stop-server` while the service is on: a build could start its own server
  before systemd does.

## `the server is not from systemd`

A build or a person started sccache. Wait until no build runs, then:

    sccache --stop-server
    homebase install sccache

## The machine is slow, but the processors are idle

It waits for the disk. See [limits](limits.md#the-disk-is-often-the-real-limit). If `buildq --status`
says `brake ON` with a temperature, the drive is [too hot](limits.md#a-drive-that-gets-too-hot).

## "No space left on device", but the disk has room

Probably `/tmp` is in memory and full. `df -h /tmp` shows it. Remove what you do not need there,
and set `TMPDIR` to a folder on the disk for the program that filled it.

## An agent does not come back

- `roost status` says why. After three starts in an hour roost stops; `roost on NAME` begins again.
- The agent asks something that roost does not know, for example if you trust the folder. Answer
  it once by hand, in tmux or with `roost run NAME`.
- You ended it with `/exit`. That is a normal end, and roost leaves it alone. `roost on NAME` brings
  it back.
- `roost` keeps the search path from the moment when its timer was made. If the agent program is
  in a new place: `roost install`.

## A worker with a model server does not start

It waits until the server is there and has the model. `roost status` says so.

- **Is the server there?** `curl http://192.0.2.10:8000/v1/models`, with your address.
- **Is the name right?** It must be in that list, letter for letter. If your server accepts a name that
  it does not list, set the profile again while the server runs: homebase then sees that, and the
  sessions start without the look.

      homebase profile set claude-local --url http://192.0.2.10:8000 --model my-model

- **`The server refuses the key`**: give the new one with `--key-file FILE`, or in the guide under
  `Change a worker`.
- **`others can read ...`**: run the `chmod 600` that it names. roost does not take a key file that is
  not private.

## `this roost is too old for profiles`

homebase writes settings for roost 0.2.0 or later. If homebase put roost in: `homebase update roost`.
If you did: `roost self-update`, from 0.3.0 on; before that, install it again as you did.

## `... is yours; not changed`

You wrote or changed this file, so homebase leaves it. Add the lines that it shows, or run the same
command with `--edit-mine`: it adds them and keeps a dated copy.

## `coor join` finds no broker

- The repository is private, or it has no file `.coor.toml`. See
  [GitHub sign-in](broker.md#5-github-sign-in) and
  [private repositories](broker.md#private-repositories).
- You may only read the repository. Then an admin of the broker must allow you; coor shows the command
  for the admin.

## The broker refuses an agent

`coor doctor --home ~/agents/NAME/coor` shows the reason. After 90 days the token has ended:
[new token](agents.md#tokens-end). If all agents are refused at once, look at
`coor token list --home ~/.coor/broker-admin`.

## An agent gets the messages of another one

They share a token or a name. Give each its own: [agents](agents.md).

## A tool is bad after an update

    homebase update --back buildq

## None of this helps

[Open an issue](https://github.com/NeoTech/homebase/issues) with the output of `homebase check`. Look
through it first: it has the names of your folders and workers.
