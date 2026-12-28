# Contributing

Issues and pull requests are welcome. Before a larger change, open an issue.

    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked        some seconds; needs git and python3
    shellcheck -x homebase tests/*.sh tests/standins/buildq tests/standins/c* tests/standins/loginctl tests/standins/s*
    tests/container.sh         some minutes; needs a recent Docker (tried with version 29)

None of these tests touches your own settings, sessions or services: each one has a new HOME, and
homebase finds only stand-ins there. The container takes the real buildq and roost from their releases.

- Read the rules in [DESIGN.md](DESIGN.md). The first ones: look before you change, never over a
  file of the user, `--dry-run` changes nothing, no secret on the screen.
- Each question of the guide is also an option of a command, and both go through the same code.
- Few crates. A new one, or a new option, needs a good reason.
- No `unwrap`, `expect`, `panic` or index that can fail outside of tests; clippy refuses them.
- What differs between systems goes into `src/sys.rs`.
- A fix comes with a test that shows the fault.
- Nothing about one project, person or machine.
- Simple English. Only numbers that somebody measured, or say that they are a guess.
- Screens and commands in the documents are copied from a run, not from memory.
- Add a line to [CHANGELOG.md](CHANGELOG.md).

For a fault, send the output of `homebase check`. Look through it first: it has the names of your
folders and workers.

## A new version of a tool

Change the release and its commit in [versions](versions). The table at the top of the
[README](README.md) names them too. `tests/container.sh` tries the new buildq and roost.

What you send is under the Apache License 2.0, as the rest.
