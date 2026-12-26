# Services, timers and linger

On Linux, two things run in the background. Both are services of your user, not of the system: they
need no root, and `systemctl --user` controls them.

| Service | What it does | Made by |
|---|---|---|
| `sccache.service` | the one sccache server for all builds | homebase |
| `roost.timer` and `roost.service` | one look at the agent sessions each minute | `roost install`, which homebase runs |

Their files are in `~/.config/systemd/user/`.

    systemctl --user status sccache
    systemctl --user list-timers roost.timer
    journalctl --user -u roost -n 50
    journalctl --user -u sccache -n 50

The broker is not a service of this machine: it runs in the Cloudflare account. buildq has no
service at all; the builds share their threads among each other.

## The timer of roost

The first look comes one minute after the start of the machine, then one each minute. In each look,
roost starts the sessions that are gone, in their tmux panes.

homebase starts the timer only when roost knows a session and `roost doctor` finds nothing wrong. In
the guide, it waits for the first start of each worker, because a new agent first asks for its login.
To start it later:

    homebase install roost

To stop it for some time, for example while you repair something:

    systemctl --user stop roost.timer
    systemctl --user start roost.timer

The sessions run on without the timer. They only do not come back by themselves. For one session, use
`roost off NAME` and `roost on NAME`.

If you put the agent program into a new place, run `roost install` again: the timer keeps the search
path from the moment when it was made.

## The sccache server

It starts with the machine and comes back when it dies. It has a clean environment on purpose; the
reason is in [DESIGN.md](../DESIGN.md#decisions). Its settings are in `~/.config/sccache/config`. After
a change, when no build runs:

    systemctl --user restart sccache

Do not start or stop it with the `sccache` command itself. If a build does that, homebase tells you
in `homebase check`.

## Linger

Without "linger", Linux starts the services of a user only when this user logs in, and ends them after
the last logout. Then your agents stop when you close ssh, and nothing comes back after a reboot.

homebase tries to turn it on. If your system does not permit that, it shows the line for the
administrator:

    sudo loginctl enable-linger USER

To see if it is on:

    loginctl show-user "$USER" --property=Linger

`homebase check` shows it too: `ok      linger    your services start with the machine`.
