# The first run, step by step

For a person who sets up a server for the first time. You need about half an hour, and 15 minutes
more if your team has no broker yet. You can stop at each point and go on later.

The screens below come from a test run with stand-ins for the tools and with invented names. The
numbers will be different on your machine.

## Before you begin

1. **An account for the agents.** They work with the rights of this account and can read all its
   files. So use a normal account that is only for them, not your own and not root. The
   administrator of the server makes one, for example with `sudo adduser agents`.
2. **Log in with ssh as this account.** Not with `su` or `sudo`: then there is no systemd session,
   and nothing can run in the background.
3. **The programs that homebase needs:**

       sudo apt install git curl tmux sccache

   If you forget one of them, homebase names it and waits for you. If the agents work with GitHub, they also want `gh`. **If `gh` is there, log
   in with it first: `gh auth login`.** With `gh` 2.49 or later, the installer of coor uses it to
   check who built the program, and stops without a login.
4. **A login for the agents**: an account for Claude Code or Codex, or the address of a model server
   of your own.
5. **The repository** that they shall work on, and a git login on this server that can clone it.

## Start

    f=homebase-linux-x86_64
    u=https://github.com/NeoTech/homebase/releases/latest/download
    curl -fLO "$u/$f" -fLO "$u/SHA256SUMS"
    sha256sum --ignore-missing -c SHA256SUMS && install -D "$f" ~/.local/bin/homebase
    ~/.local/bin/homebase

This is for an x86-64 processor; for ARM, the first line is `f=homebase-linux-arm64`.

At each question:

- **Enter** takes the answer in `[ ]`, which is the recommended one.
- **`b`** goes back to the question before.
- **`q`** stops. So does Ctrl-C.

First you see what the machine has:

    This machine
    ok      machine, systemd, git, curl, tmux, gh
    missing coor, buildq, roost: the set up can put them in
    note    linger    your services run only while you are logged in: loginctl enable-linger (or with
                      sudo, and your user name)
    wrong   PATH      add this line to ~/.profile and log in again: export
                      PATH="$HOME/.local/bin:$PATH"
    note    sccache   not set up: homebase install sccache

    What do you want to do?
      1) Set up this machine  (recommended)
      2) Add a worker
      3) Change a worker
      4) Coordinator
      5) Check everything
      6) Update tools
      7) Remove
      8) Stop
    Number [1]:

If it says `wrong   PATH`, do that at some time: without it, your shell does not find `coor`,
`buildq` and `roost`. homebase itself finds them.

## The questions

**1. Which tools?** All four are best for several agents. Only builds, without agents: `2 3`.

    Which tools?
      1) coor     messages and queues between the agents, over a broker
      2) sccache  keeps compiled Rust code, for all agents together (is there)
      3) buildq   one queue for all builds, so that they do not fight
      4) roost    brings agent sessions back after a crash or a reboot
    Numbers; all of them is best for several agents [1 2 3 4]:

**2. How much may builds use?** homebase works out two numbers from your machine. Take them;
[limits](limits.md) says how to find better ones later.

    Threads for all builds together [15]:
    Builds at the same time [3]:

**3. Which repository do the agents work on?** `OWNER/NAME` for GitHub, another address for git, a
full path on this machine, or `none`. Each worker gets a clone of its own. Do not write a user name
or a key into the address: homebase refuses that, because it would stand in a settings file.

**4. How many new workers?** Begin with one or two. More are quickly added.

**5. Their names.** Small letters, digits and `-`. The proposal is the name of the machine with a
number. A name must be new for the whole team, also on other machines.

**6. What kind of agent?**

    What kind of agent is anna, ben?
      1) Claude Code with a login  (recommended)
      2) Claude Code with your own model server
      3) Codex with a login
    Number [1]:

- For the first one, homebase asks about **remote control**: you can see and steer the sessions at
  claude.ai and in the app.
- For the second one, it asks for the address, the name of the model and the key. What you type as
  the key does not show. homebase asks the server once which models it has, and shows them if yours
  is not there. [More about model servers](agents.md#claude-code-with-your-own-model-server)

**7. A coordinator?** One more session that gives the others work. It is useful from about three
workers on.

Two more questions come only when they are needed: if homebase shall use the admin login of your
broker for the tokens, and if it may add its lines to settings that you wrote yourself.

## The list of changes

Now homebase shows everything that it will do, and asks once. Until here, nothing has changed. A
part of the list:

    This will be done (20):
      - install coor as ~/.local/bin/coor (from https://github.com/NeoTech/agent-swarm, release v0.1.25)
      - write ~/.config/sccache/config
      - write ~/.config/systemd/user/sccache.service
      - start the sccache server, now and after each start of the machine: systemctl --user enable
        --now sccache
      ...
      - make the agent anna in ~/agents/anna: coor agent new, with your sign-in at GitHub
      ...
      - start roost, one look at the sessions each minute: roost install

    Do it [yes]:

`no` changes nothing and goes back to the menu. After a `yes`, homebase builds buildq and roost.
That takes some minutes.

If a line `TO DO` says that a step needs root, let the administrator do it. The usual one is
`sudo loginctl enable-linger USER`; [why](services.md#linger).

## The steps that only you can do

homebase shows each command and can run it for you:

      1) Run it here now  (recommended)
      2) I did it somewhere else: look now
      3) Later
    Number [1]:

**The broker.** The agents talk over it. One team has one broker, for all its machines.

    The broker
      1) My team has a broker: connect to it  (recommended)
      2) Make a new broker (in your own Cloudflare account, about 15 minutes)
      3) Later

- **1**: coor shows an address and a code. Open the address in a browser on any device, type the
  code, and allow it.
- **2**: read [your own broker](broker.md) first. homebase goes through the same steps with you.
- For a **private repository**, the first way does not work. Read
  [private repositories](broker.md#private-repositories).

Then each worker gets its folder, its clone and its login. Without the admin login of the broker, you
sign in with GitHub one time for each worker.

**The first start of each worker.** Here you log in to Claude Code or Codex, and say that you trust
the folder. Then type `/exit` (for Codex `/quit`), and homebase goes on with the next one:

    First start of anna
    It shows how to log in, and asks if you trust its folder. Answer it, and then type /exit to come
    back here.

        roost run anna

The workers of one account share the login of Claude Code, so the later ones should ask only about the
folder.

**roost takes over.** From now on it looks once a minute if all sessions run:

    All workers are ready. Shall roost look after them from now on [yes]:

## Look at your agents

    tmux attach -t main

In tmux, `Ctrl-b w` shows all sessions, and `Ctrl-b d` leaves them alone again. They run on.

Now give an agent its first work, as in any other session of it. Then:

    homebase check                 each line should say ok
    roost status                   what runs, and the last events

At last, do the [reboot test](reboot-test.md). It shows if all comes back without you.

## The same without questions

    homebase setup --repo OWNER/NAME --workers anna,ben --profile claude --coordinator lead --dry-run

Without `--dry-run`, it does it, and at the end it names the steps for a person. In a terminal it
asks once before the changes; `--yes` leaves that question out. `homebase login` then goes through
the steps that are left. Without a terminal it only lists them.

## Stopped in the middle?

Start `homebase` again. It looks at the machine, not at a diary, and the first line of the menu says
for example `Go on with what is left: connect to the broker, folder and login of anna`.
