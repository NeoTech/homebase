# Take it out again

    ./homebase uninstall --check       what would go
    ./homebase uninstall               all, or name the tools

Do it when no build runs. It stops the timer of roost and the sccache server, and removes the
files that homebase wrote. A file that you changed stays, and homebase says so. The agent sessions
in tmux run on.

These things stay, because they are your data or can be used by others:

| What | How to remove it |
|---|---|
| the agents and their logins | first end their tokens, `coor token revoke --agent NAME --home ~/.coor/broker-admin`, and look for work that is not pushed; then delete `~/agents/NAME` |
| your own login of coor | delete `~/.coor`. Not if you own a broker: the admin secret is there |
| the cache | delete `~/.cache/sccache` |
| the notes of roost and buildq | delete `~/.local/state/roost` and `~/.local/state/buildq` |
| starting without a login | `loginctl disable-linger`, if nothing else of yours needs it |
| packages such as tmux and sccache | with your package manager |

The broker goes with all its messages, for the whole team:

    coor admin cloudflare teardown --account broker --confirm coor-broker --dry-run
    coor admin cloudflare teardown --account broker --confirm coor-broker

Then end its tokens in the Cloudflare dashboard, and delete the OAuth app in GitHub.
