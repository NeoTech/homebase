# Design

Why homebase is as it is. The [README](README.md) says how to use it.

## Rules

1. **No copy of a tool.** What a tool can do itself, homebase leaves to the tool: `coor agent new`
   makes the login of an agent, `roost setup` makes its folder, `roost install` makes the timer,
   `coor install` makes the broker.
2. **Safe to run again.** Each step looks first, does only what is missing, and says what it did.
3. **Never over a file of the user.** homebase writes down each file that it makes, with its
   sha256. A file that is not in this list, or that has another sum now, belongs to the user.
   `remove` uses the same list. With `--edit-mine` or a yes in the guide, homebase adds its lines and
   keeps a dated copy.
4. **No root.** Steps that need it are shown with the reason, never run.
5. **No secret** in the repository, on the screen, in a log or on a command line. A key is typed
   hidden or read from a file. A token goes from one private file to another.
6. **Each tool can be left out.**

## Decisions

**One way for the guide and for the commands.** Both make the same order (`src/job.rs`), and the same
steps run it. So the guide can do nothing that a script cannot do.

**The list of changes is a run without changes.** The steps run two times: first they only collect
what they would do, then they do it. There is no second description of the changes that could be
wrong. `--dry-run` is the first run alone.

**One question before the changes, not one for each.** Many small questions teach people to press
Enter. One list can be read.

**What is left is read from the machine**, not from a diary. The settings of roost are the memory: a
worker that is in them and has no folder or no login is a worker to finish. So homebase can stop at
any point, also in a crash, and go on.

**Text, not a full-screen program.** Questions one after the other work over ssh, on a phone, in a
small window and with a screen reader, and what was said stays on the screen.

**Three crates.** `libc` for the terminal, signals and the free disk; `sha2` for the sums of the files;
`toml_edit` to change one session in a settings file and leave the comments and the order as they are.
The rest is the standard library and the programs that the tools need anyway.

**One file `versions`**, which is inside the program. It has a git address, a release and its full
commit for each tool. The programs come from the release, and homebase compares each with the sha256
that the release names; for coor its own installer does that. This finds a broken download. It does not
find a release that its owner changed later. Where a release has no program for the system, cargo
builds the commit, and git checks the content by its hash. `install` never changes a version that is
there; only `update` does.

**Programs go to `~/.local/bin` with a rename.** A running program keeps its old file. The version
before is kept, for `update --back`. A build that runs or waits goes on with its old buildq, and both
versions share one queue.

**A tool may update itself.** Then its file is not the one that homebase wrote. homebase asks the release
of that version for its checksums: a file with one of them still belongs to homebase, every other one
is a change by the user and stays.

**A running session is not touched by an update.** `roost restart NAME` does that when the session
is not busy, and the person decides when.

**Kinds of agents are profiles of roost.** roost starts the sessions, so it must know them; a second
list in homebase could only become wrong. roost itself reads new settings (`roost doctor` with a
second file) before homebase puts them in.

**A key for a model server is in a file of its own**, mode 0600, and the settings only name the file.
So the settings can be shown and copied.

**homebase asks a model server once for its list.** roost lets a session wait until the server lists
the model. Some servers accept a name that they do not list, and then the session would wait for ever.
So homebase looks when the profile is made, and leaves the wait out in that case.

**The first start is by hand.** A new agent asks for its login and if it may trust the folder. roost
could not answer that, and nobody should do it without a look.

**roost starts only when it knows a session**, and after its own `doctor` found nothing wrong.

**sccache is one systemd user service with `env -i`.** A client starts a server if there is none,
and that server keeps the environment of the build: its TMPDIR, its limits, and the pipe for cargo's
threads. When that build ends, the server can wait for threads for ever. Then all builds stand still
on an idle machine, which looks like anything but a cache problem. The service starts before any
build, without these variables, and comes back when it dies. A server that hangs is not restarted by
itself, because that breaks running builds: `check` sees it and names the command.

**The size of the cache is in the settings file of sccache, not in the service.** So a server that
was started in another way does not use a smaller size and throw the cache away.

**sccache and tmux come from the system.** The package manager updates them, and homebase would need
root or a long build.

**First limits come from processors, memory and free disk.** The disk counts because many links at
the same time stop a machine long before its processors are full. The numbers are careful guesses,
written once; `buildq` brakes by itself when the disk or the memory cannot follow, or when a drive is
too hot. homebase writes the two temperatures into the settings, only on Linux, so that people see
them: a good value depends on the drive.

**Agents learn of buildq from a text**, `CLAUDE.md` in the folder above their clone. A false `cargo`
on the search path would do it without a word, but nobody would understand the wait. The clone
itself stays clean.

**`coor agent new --mode wrap`, not `coor agent init`.** The second one makes an agent that runs
without a terminal, under a service of its own. roost looks after sessions in tmux, and these are
the wrapped ones.

**`remove` leaves the agents.** Their folders hold logins and maybe work that is nowhere else.

**What differs between systems is behind one trait** (`src/sys.rs`): services, the start with the
machine, memory, packages. macOS has a small version of it that starts nothing.

## Tests

- `cargo test`: all tools and systemd are stand-ins, each time in a new HOME, and homebase sees only
  the programs that the test links. `tests/commands.rs` runs the commands. It checks that a second run
  and `--dry-run` change nothing, that files of the user stay, that no secret is shown, and that
  `remove` leaves HOME as before. `tests/guide.rs` answers the guide in a pseudo terminal.
- `tests/container.sh`: a new container with real systemd, tmux, sccache, cargo, buildq and roost;
  coor and the agent are stand-ins. It ends an agent, stops the sccache server, and starts the
  container again as a reboot. It needs no `--privileged`: the option `writable-cgroups` is enough
  for systemd.
- On macOS: the unit tests, `check`, and buildq in, used and out again.

## Open

- Not tried with real things: a new broker on Cloudflare, the sign-in at a real broker, the first start
  of Claude Code and of Codex, a model server. Before a release, do it by hand on a clean machine with
  a test account.
- How many agents the free plan of Cloudflare carries. Not measured, so not promised.
- Services on macOS (launchd), and roost there.
- Other systems than Debian and Ubuntu: only the package names in the hints differ, as far as we know.
