# What goes wrong, and what to do

Begin with `./homebase doctor`. It names the next step for each part.

## All builds stand still, and the machine has nothing to do

The sccache server hangs: many builds run, but there is almost no load.

    timeout 10 sccache --show-stats || systemctl --user restart sccache

Builds that run at that moment can fail; start them again. The usual reason is a server that was
started by a build. It keeps the variables of that build, and a pipe to share threads that nobody
fills any more. For that reason homebase runs the server with systemd and a clean environment.

- Do not run `sccache --start-server` by hand.
- Do not run `sccache --stop-server` while the service is on: a build could start its own server
  before systemd does.

## "a sccache server runs that is not from systemd"

A build or a person started it. Wait until no build runs, then:

    sccache --stop-server
    ./homebase install sccache

## The machine is slow, but the processors are idle

It waits for the disk. See [limits](limits.md#the-disk-is-often-the-real-limit).

## "No space left on device", but the disk has room

Probably `/tmp` is in memory and full. `df -h /tmp` shows it. Remove what you do not need there,
and set `TMPDIR` to a folder on the disk for the program that filled it.

## There is no systemd for this user

- You came with `su` or `sudo -u`. Log in with ssh, or use `sudo machinectl shell USER@`.
- In a container there is often no systemd. Then use only coor and buildq, and `roost watch` in a
  terminal.

## Nothing runs after a reboot until I log in

Linger is off: `sudo loginctl enable-linger USER`.

## An agent does not come back

- `roost status` says why. After three starts in an hour roost stops; `roost on NAME` begins again.
- The agent asks something that roost does not know, for example if you trust the folder. Answer
  it once by hand.
- `roost` keeps the search path from the moment when its timer was made. If the agent program is
  in a new place: `roost install`.

## The broker refuses an agent

`coor doctor --home ~/agents/NAME/coor` shows the reason. After 90 days the token has ended:
[new token](agents.md#tokens-end). If all agents are refused at once, look at
`coor token list` with the admin login.

## An agent gets the messages of another one

They share a token. Give each its own: [agents](agents.md).

## The install of coor stops at the "attestation"

With a newer `gh` on the machine, coor also checks who built its program, and `gh` may want a login
for that: `gh auth login`.

## cargo cannot build buildq or roost

It needs a new Rust (`rustup update`) and a C linker (`sudo apt install build-essential`).

## A tool is bad after an update

    ./homebase update --back buildq
