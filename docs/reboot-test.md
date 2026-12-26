# Reboot test

Do this once before you trust it, and after a larger change. You need about ten minutes.

First a crash:

1. `homebase check` says `All is well`.
2. `tmux attach -t main`, go to the pane of an agent, and note what it did last.
3. In another terminal: `roost status` shows the process number of each session. End one with
   `kill -9 NUMBER`.
4. After one to two minutes the agent is back in the same pane, with the same conversation. If
   not: `roost status` and `~/.local/state/roost/events.log`.

Then the reboot:

1. No build runs (`buildq --status`), and all work is saved.
2. `loginctl show-user "$USER" --property=Linger` says `Linger=yes`. If not:
   [linger](services.md#linger).
3. `sudo reboot`. **Wait three minutes before you log in.** That is the test: the sessions must
   start without you.
4. Log in. `roost status` shows sessions that started before your login.
5. `homebase check` says `All is well`.

What an agent did in the background is gone after a reboot. A line `wake = "..."` in the settings
of roost tells the agent how to go on.

The automatic tests of homebase do the same in a container, with stand-ins for the agents. Your
machine and your agents are not in that test, so do it yourself.
