# Contributing

Issues and pull requests are welcome. Before a larger change, open an issue.

    shellcheck -x homebase tests/*.sh tests/standins/*
    tests/standin.sh           some seconds; needs git and python3
    tests/container.sh         some minutes; needs a recent Docker (tried with version 29)

Neither test touches your own settings, sessions or services.

- Read the rules in [DESIGN.md](DESIGN.md). The first ones: look before you change, never over a
  file of the user, `--check` changes nothing, no secret on the screen.
- Bash and common programs, no other language. A new option needs a good reason.
- A fix comes with a test that shows the fault.
- Nothing about one project, person or machine.
- Simple English. Only numbers that somebody measured, or say that they are a guess.
- Add a line to [CHANGELOG.md](CHANGELOG.md).

For a fault, send the output of `./homebase doctor`. Look through it first: it has your folder names.

What you send is under the Apache License 2.0, as the rest.
