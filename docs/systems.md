# macOS and Windows

homebase is made for a Linux server with systemd. A part of it works on macOS, and a
smaller part on Windows.

| | Linux | macOS | Windows |
|---|---|---|---|
| homebase itself | yes | a part, see below | a smaller part, see below |
| coor | yes | yes | yes, without `coor agent new` |
| buildq | yes | yes, [with differences](https://github.com/NeoTech/buildq#on-macos) | yes, [with differences](https://github.com/NeoTech/buildq#on-windows) |
| sccache | as a service | without a service | without a service |
| roost | yes | no | no |

## macOS

    brew install git curl sccache
    mkdir -p ~/.local/bin
    curl -fL -o ~/.local/bin/homebase https://github.com/NeoTech/homebase/releases/latest/download/homebase-macos-arm64
    chmod +x ~/.local/bin/homebase
    export PATH="$HOME/.local/bin:$PATH"
    homebase check
    homebase install coor sccache buildq

- **A Mac with an Intel processor** has no finished program: install Rust from
  [rustup.rs](https://rustup.rs), then `cargo install --locked --git https://github.com/NeoTech/homebase`.
  homebase builds buildq with it too.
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

homebase for Windows is made for a shell of [MSYS2](https://www.msys2.org). Open "MSYS2 UCRT64":

    pacman -S git curl mingw-w64-ucrt-x86_64-sccache
    mkdir -p ~/.local/bin
    curl -fL -o ~/.local/bin/homebase.exe https://github.com/NeoTech/homebase/releases/latest/download/homebase-windows-x86_64.exe
    echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.profile && . ~/.profile
    homebase check
    homebase install coor sccache buildq

- **What works:** `check`, `install`, `update` and `remove` for coor, sccache and buildq.
- **What does not:** `setup`, `worker`, `profile` and `login`, the questions of `homebase` without a
  command, services, and roost. homebase says so.
- **Where things are:** the programs in `~/.local/bin` of MSYS2. The settings of cargo are in
  `%USERPROFILE%\.cargo`, and those of buildq in `%APPDATA%\buildq`, because these programs look
  there.
- **coor** uses `~/.coor` of the shell that starts it. In MSYS2 that is another folder than in
  PowerShell. Set `COOR_HOME` if you use both.
- **A program that runs** cannot be replaced on Windows. Before `homebase update`, end coor and buildq.
- Windows can warn about the downloaded program: it has no signature. Compare its sha256 with
  `SHA256SUMS` of the release.

What is tested automatically, on Windows Server 2025 in MSYS2: the three tools go in, run, and go out
again.

WSL 2 is a Linux. With systemd turned on in it, homebase could work there. Nobody has tried that.
