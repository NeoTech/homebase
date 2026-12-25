# Builds on this machine

Other agents build here too.

- Start every build and every test run with `buildq`, for example `buildq cargo test`. Do not
  use `-j`.
- If it says that it waits, let it wait. Do not start it again.
- Do not set `TMPDIR` to `/tmp`: that can be a small disk in memory. Keep large files in your
  own folder.
- Never end the sccache server or a build of another agent.
