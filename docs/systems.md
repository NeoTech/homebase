# macOS and Windows

homebase is made for a Linux server with systemd. A part of it works on macOS. It does not run on
Windows.

| | Linux | macOS | Windows |
|---|---|---|---|
| homebase itself | yes | a part, see below | no, it does not build there |
| coor | yes | yes | yes, without `coor agent new` |
| buildq | yes | yes, [with differences](https://github.com/NeoTech/buildq#on-macos) | yes, [with differences](https://github.com/NeoTech/buildq#on-windows) |
| sccache | as a service | without a service | not from homebase |
| roost | yes | no | no |

## macOS

    brew install git curl sccache
    cargo install --locked --git https://github.com/NeoTech/homebase
    homebase check
    homebase install coor sccache buildq

- **What works:** `check`, the programs coor and buildq, and the line for sccache in the settings of
  cargo. `update` and `remove` work for them too.
- **What does not:** homebase starts no services there. sccache starts with the first build.
- **No roost:** sessions do not come back by themselves, and there are no profiles, no coordinator and
  no agent with a model server of your own. homebase says `roost runs on Linux only`.
- **buildq on macOS** does not measure the pressure or the temperature of the disk, so nothing slows
  builds down there. If the machine gets slow, set fewer threads.
- `homebase worker add NAME --profile claude` makes a worker with coor only, and you start it with
  `~/agents/NAME/start.sh`. Nobody has tried that on macOS yet.

What is tested automatically on macOS (Apple Silicon): homebase builds, `check` runs, and buildq goes
in, runs a command and goes out again. coor and sccache were not tried there with homebase.

## Windows

homebase needs Unix. coor and buildq have versions for Windows; install them as their own pages say:

- [coor](https://github.com/NeoTech/agent-swarm#readme)
- [buildq](https://github.com/NeoTech/buildq#on-windows)

WSL 2 is a Linux. With systemd turned on in it, homebase could work there. Nobody has tried that.
