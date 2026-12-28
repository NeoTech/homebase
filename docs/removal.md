# Update and undo

Each of these commands first shows its list of changes, and asks once. `--dry-run` only shows it.

## Update

    homebase self-update
    homebase update --dry-run
    homebase update

- homebase comes first: it knows one exact version of coor, buildq and roost. sccache and tmux come
  from your system, with its updates.
- **A program that you installed yourself stays.** homebase says so, and `homebase check` names the
  command if it is too old.
- **Sessions run on** with the old programs. They take the new coor when they start again:
  `roost restart NAME`, one after the other. It waits until the session is not busy.
- **Builds that run or wait** go on with the old buildq.
- **A tool that updated itself** (`buildq self-update`, `roost self-update`) counts as put in by homebase, as
  long as the file is the one of its release. A later version than homebase knows stays.
- `homebase self-update` came with 0.4.0. An older one: [install](../README.md#install) it again.
- If you have your own broker: [first the broker](broker.md#update).

## Back to the version before

    homebase update --back buildq

homebase keeps the program before the last update, one for each tool. The same command again brings
the newer one back.

## Undo a change in settings

Before homebase changes a file, it keeps a copy with the date in its name:

| File | Where the copy is |
|---|---|
| a file that homebase wrote | `~/.local/state/homebase/copies/` |
| a file that is yours, after `--edit-mine` or a yes in the guide | next to the file, `NAME.homebase-DATE-TIME` |
| the private file of a model server | next to the file, also private |

To undo it, copy the old one back.

## Take it out again

    homebase remove --dry-run       what would go
    homebase remove                 all, or name the tools

Do it when no build runs. It stops the timer of roost and the sccache server, and removes the files
that homebase wrote. If it added the line for sccache to your cargo settings, it takes that line out.
A file that you changed stays, and homebase says so. The agent sessions in tmux run on.

For one worker only: [`homebase worker remove NAME`](agents.md#change-or-remove-a-worker).

These things stay, because they are your data or can be used by others:

| What | How to remove it |
|---|---|
| the agents and their logins | first end their tokens, `coor token revoke --agent NAME --home ~/.coor/broker-admin`, and look for work that is not pushed; then delete `~/agents/NAME`. After a sign-in with GitHub, `NAME` is the `agent_id` in `~/agents/NAME/coor/config.toml` |
| address and key of a model server | delete `~/.config/roost/PROFILE.env` |
| your own login of coor | delete `~/.coor`. Not if you own a broker: the admin secret is there |
| the cache | delete `~/.cache/sccache` |
| the notes of roost and buildq | delete `~/.local/state/roost` and `~/.local/state/buildq` |
| starting without a login | `loginctl disable-linger`, if nothing else of yours needs it |
| packages such as tmux and sccache | with your package manager |
| homebase itself | `cargo uninstall homebase`, or delete the file that you downloaded |

End the tokens before you remove coor, or you have no program for it.

The broker goes with all its messages, for the whole team:

    coor admin cloudflare teardown --account broker --confirm coor-broker --dry-run
    coor admin cloudflare teardown --account broker --confirm coor-broker

Then end its tokens in the Cloudflare dashboard, and delete the OAuth app in GitHub. We ran only the
line with `--dry-run`.
