# Agents, profiles and tokens

One worker = one session + one folder + one login on the broker.

    ~/agents/anna/
      coor/          its coor home: settings and token (only you can read it)
      PROJECT/       its own clone, with the name of the repository; or work/ without one
      CLAUDE.md      the rules for builds on this machine; yours to change
      tmp/           its TMPDIR, on the disk
      start.sh       starts it by hand, without roost

Never share one of these. Two agents with one token are one agent for the broker: one gets the
work and the messages of the other. Two agents in one clone change files under each other's hands.

What the session is stands in `~/.config/roost/config.toml`. homebase writes it, and roost starts
the sessions from it.

## Add a worker

`homebase`, then `Add a worker`. It asks for the name, the repository and the kind. Or:

    homebase worker add anna ben --profile claude                the repository of the machine
    homebase worker add carl --profile codex --repo OWNER/OTHER  another one
    homebase worker add dora --profile claude --repo none        an empty folder
    homebase worker add eve --profile claude --no-coor           without the broker
    homebase worker add finn --profile claude --role reader      may only read messages

- **The repository of the machine** is the one from the set up. It is the line `repo` at the top of
  the settings of roost.
- **A name** has small letters, digits and `-`, at most 31 of them. It must be new for the whole
  channel, not only for this server.
- **Run it again** if something went wrong, for example `homebase worker add anna`. It does only what
  is missing.

After that, start each new worker once by hand (`homebase login` shows how), or `roost run anna`.
When roost looks after the sessions already, it starts the new one by itself; its first questions
then wait for you in tmux.

## Profiles: kinds of agents

A profile says what a session is. Several workers can share one.

| Profile | What it is |
|---|---|
| `claude` | Claude Code with your login |
| `claude-local` | Claude Code with a model server of your own |
| `codex` | Codex with your login |
| `coordinator` | a session of another profile that comes back always |

    homebase profile list
    homebase profile set claude --kind claude --remote-control

`--remote-control` lets you see and steer the sessions at claude.ai and in the app. It needs a login
with a claude.ai account, not an API key. `--always` brings a session back also after a normal end.

All workers with a login share that of your account: `~/.claude` or `~/.codex`. You log in one time,
at the first start.

### Claude Code with your own model server

The server must speak the language of the Claude API (`POST /v1/messages`). Give the address without
`/v1` at the end; homebase takes it away if it is there.

    homebase profile set claude-local --url http://192.0.2.10:8000 --model my-model --key-file key.txt
    homebase worker add anna --profile claude-local

- **The key** comes from a file (`--key-file`) or from a pipe (`--key-stdin`), or you type it hidden
  in the guide. Without a key, leave it out. It goes only into `~/.config/roost/claude-local.env`
  with mode 0600. Delete `key.txt` after it.
- **homebase asks an `http` server once** which models it has (`/v1/models`). If yours is not in the
  list, the guide shows you the names:

      The server answers, but my-model is not in its list. Some servers accept a name that they do not
      list.
        1) org/model-a
        2) org/model-b
        3) keep my-model. Its sessions then start without a look at the server
      Number [3]:

- **If the model is in the list, or the server gives no answer now**, a session starts only when the
  server is there and has the model. Until then it waits, and `roost status` says so. With an `https`
  address there is no such look.
- **Two servers or models:** a second profile with another name:
  `homebase profile set fast --kind claude-local --url ... --model ...`
- **Change it later:** the same command, or in the guide `Change a worker`. The key stays if you give
  none.

### A coordinator

One more session that gives the others work and keeps the overview. In the guide it is `Coordinator`
in the menu; as a command:

    homebase worker add lead --profile coordinator

It is a session like the others, but roost brings it back also after a normal end. It needs roost. On
the broker it is a `worker`. What it does is up to you: tell it in its first session, or in a file of
the repository.

## Change or remove a worker

    homebase worker list
    homebase worker change anna --profile codex
    homebase worker change anna --repo OWNER/OTHER
    homebase worker remove anna

- **A change** counts from the next start: `roost restart anna`. It waits until the session is not
  busy. With another repository, the worker gets a new folder next to the old one, and the old one
  stays.
- **Remove** takes the worker only out of the settings of roost. Its folder, its login, its
  conversations and a session that runs stay. End the session yourself with `/exit`. homebase prints
  the command that ends the login on the broker. Then look for work that is not pushed, and delete
  `~/agents/anna`.

## Settings that are yours

homebase changes `~/.config/roost/config.toml` as long as nobody else changed it. After that, it is
yours: homebase shows you the lines to add. With `--edit-mine`, or a yes to that question in the
guide, it adds them itself. It keeps your comments and puts a copy with the date next to the file.

What homebase does not ask for, you can write there yourself: see the
[settings of roost](https://github.com/NeoTech/roost#settings). For example `wake`, a line that roost
types after a start so that the agent goes on with its work.

## Roles on the broker

Give the smallest one that the work needs.

| Role | May |
|---|---|
| `reader` | read messages |
| `sender` | also send |
| `worker` | also claim work and take leases |

You are the maintainer. Your own login is in `~/.coor`. The admin login is in a folder of its own,
`~/.coor/broker-admin`. No agent gets either of them, and homebase refuses the role `admin`.

## Where the tokens come from

- **With the admin login** (`--admin-home ~/.coor/broker-admin`, or a yes in the guide), homebase lets
  coor make one token for each worker. It goes from one private file to another. You never see it.
- **Without it**, you sign in with GitHub one time for each worker. The broker then knows the agent
  under a longer name, `gh-NUMBER.anna`. It is the `agent_id` in `~/agents/anna/coor/config.toml`.

## Tokens end

After 90 days. `homebase check` asks the broker about each agent, and
`coor token list --home ~/.coor/broker-admin` shows the dates. For a new token from the admin login:

    umask 077
    coor token issue anna --role worker --out ~/anna.token --home ~/.coor/broker-admin
    coor agent new anna --token-file ~/anna.token
    rm ~/anna.token
    roost restart anna

Then end the old one with `coor token revoke ID --home ~/.coor/broker-admin`. An agent that signed in
with GitHub uses `coor login --refresh --home ~/agents/anna/coor --channel OWNER/REPOSITORY`.

These commands are from the documents of coor. We did not try them on a real broker.

## What is different with Codex

- It does not read the `CLAUDE.md` above the clone, so homebase does not write it. Put the text of
  [settings/agent-rules.md](../settings/agent-rules.md) into the file that it reads.
- roost says that it was never tested with the real Codex. If a conversation does not come back,
  roost takes the last one of the folder.

Other agents than Claude Code and Codex: homebase cannot set them up. Write them into the settings of
roost yourself, with a [`[tool.NAME]`](https://github.com/NeoTech/roost#toolname).
