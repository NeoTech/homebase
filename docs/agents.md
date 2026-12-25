# Agents, tokens and roles

One agent = one folder + one coor home + one token.

    ~/agents/anna/
      coor/          its coor home: settings and token (only you can read it)
      REPOSITORY/    its own clone
      CLAUDE.md      the rules for builds on this machine; yours to change
      tmp/           its TMPDIR, on the disk
      start.sh       starts it by hand

Never share one of these. Two agents with one token are one agent for the broker: one gets the
work and the messages of the other. Two agents in one clone change files under each other's hands.

## Make them

    homebase workers anna ben                                  with the GitHub sign-in
    homebase workers --admin-home ~/.coor/broker-admin anna    with a token from an admin
    homebase workers --role reader watcher                     may only read messages
    homebase workers --tool codex --repo OWNER/OTHER carl

homebase calls `coor agent new --mode wrap` for each name, and with `--admin-home` first
`coor token issue`. The token goes from one private file to the other. You never see it.

A name must be new for the whole channel, not only for this server.

## Roles

Give the smallest one that the work needs.

| Role | May |
|---|---|
| `reader` | read messages |
| `sender` | also send |
| `worker` | also claim work and take leases |

- **Coordinator**: an agent with the role `worker` and its own name. It takes the lease
  `coordinator:main` while it coordinates. In `~/.config/roost/config.toml`, give it
  `always = true`, so that it comes back also after a normal end.
- **Maintainer**: you. Your own login is in `~/.coor`, from `coor join`. The admin login is in a
  folder of its own. No agent gets either of them, and homebase refuses the role `admin`.

## Tokens end

After 90 days. `homebase doctor` asks the broker about each agent, and
`coor token list --home ~/.coor/broker-admin` shows the dates. For a new token:

    umask 077
    coor token issue anna --role worker --out ~/anna.token --home ~/.coor/broker-admin
    coor agent new anna --token-file ~/anna.token
    rm ~/anna.token
    roost restart anna

Then end the old one with `coor token revoke ID`. An agent that signed in with GitHub uses
`coor login --refresh --home ~/agents/anna/coor --channel OWNER/REPOSITORY`.

## Other agents than Claude

- The rules in `CLAUDE.md` above the clone are read by Claude Code. For another agent, put the
  text of [settings/agent-rules.md](../settings/agent-rules.md) into the file that it reads.
- coor types messages only into Claude Code by itself. Other agents need a
  [tool profile](https://github.com/NeoTech/agent-swarm/blob/main/docs/wrap.md#tool-profiles).
- roost knows `claude` and `codex`. Others need a `[tool.NAME]` in its settings.

## Remove one

    roost off anna           then end its session
    coor token revoke --agent anna --home ~/.coor/broker-admin

Take its `[[session]]` out of `~/.config/roost/config.toml`, look for work that is not pushed, and
delete `~/agents/anna`.
