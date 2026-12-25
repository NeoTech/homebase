# Design

Why homebase is as it is. The [README](README.md) says how to use it.

## Rules

1. **Only settings, scripts and instructions.** No copy of the code of a tool. What a tool can do
   itself, homebase leaves to the tool: `coor agent new` makes an agent, `roost install` makes the
   timer, `coor install` makes the broker.
2. **Safe to run again.** Each step looks first, does only what is missing, and says what it did.
   `--check` goes the same way and stops before each change.
3. **Never over a file of the user.** homebase writes down each file that it makes, with its
   sha256. A file that is not in this list, or that has another sum now, belongs to the user.
   Uninstall uses the same list.
4. **No root.** Steps that need it are shown with the reason, never run.
5. **No secret** in the repository, on the screen or on a command line. People type logins into
   the tools. A token goes from one private file to another.
6. **Each tool can be left out.**

## Decisions

**One file `versions`.** It has a git address and a full commit for each tool. The hash of a commit
covers its content, so git does the check. coor comes as a finished release; its own installer
checks the sha256. A tag alone would not be enough: it can move. `install` never changes a version
that is there; only `update` does.

**Programs go to `~/.local/bin` with a rename.** A running program keeps its old file. The version
before is kept, for `update --back`. buildq waits for the end of all builds, because the builds of
two versions would share one pool.

**A running session is not touched by an update.** `roost restart NAME` does that when the session
is not busy, and the person decides when.

**sccache is one systemd user service with `env -i`.** A client starts a server if there is none,
and that server keeps the environment of the build: its TMPDIR, its limits, and the pipe for cargo's
threads. When that build ends, the server can wait for threads for ever. Then all builds stand still
on an idle machine, which looks like anything but a cache problem. The service starts before any
build, without these variables, and comes back when it dies. A server that hangs is not restarted by
itself, because that breaks running builds: `doctor` sees it and names the command.

**The size of the cache is in the settings file of sccache, not in the service.** So a server that
was started in another way does not use a smaller size and throw the cache away.

**sccache and tmux come from the system.** The package manager updates them, and homebase would need
root or a long build.

**First limits come from processors, memory and free disk.** The disk counts because many links at
the same time stop a machine long before its processors are full. The numbers are careful guesses,
written once; `buildq` brakes by itself when the disk or the memory cannot follow.

**Agents learn of buildq from a text**, `CLAUDE.md` in the folder above their clone. A false `cargo`
on the search path would do it without a word, but nobody would understand the wait. The clone
itself stays clean.

**`coor agent new --mode wrap`, not `coor agent init`.** The second one makes an agent that runs
without a terminal, under a service of its own. roost looks after sessions in tmux, and these are
the wrapped ones.

**roost starts only when it knows a session**, and after its own `doctor` found nothing wrong.
homebase writes the sessions itself because `roost init` can only see those that run already.

**Uninstall leaves the agents.** Their folders hold logins and maybe work that is nowhere else.

## Tests

- `tests/standin.sh`: all tools and systemd are stand-ins, each time in a new HOME, and the script
  sees only the programs that it links. Fast. It checks that a second run and `--check` change
  nothing, that files of the user stay, and that uninstall leaves HOME as before.
- `tests/container.sh`: a new container with real systemd, tmux, sccache, cargo, buildq and roost;
  coor and the agent are stand-ins. It ends an agent, stops the sccache server, and starts the
  container again as a reboot. It needs no `--privileged`: the option `writable-cgroups` is enough
  for systemd.
- By hand, before a release: a clean virtual machine, a real broker on a test account, a reboot.

## Open

- How many agents the free plan of Cloudflare carries. Not measured, so not promised.
- Agents other than Claude Code: the settings exist, but nobody has tried them with homebase.
- Other systems than Debian and Ubuntu: only the package names in the hints differ, as far as we know.
