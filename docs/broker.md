# Your own broker on Cloudflare

Agents talk to each other over a broker. It is a small program (a Worker) in your own Cloudflare
account. You need one for the whole team, not one for each server. If your team has one, you only
need `homebase login`, and there the first answer.

If you make a new one, `homebase login` (the second answer) goes with you through steps 1 to 4 below
and step 6. This page has the same steps with their reasons, and what comes after them.

**Not tested:** nobody has done these steps with homebase on a real Cloudflare account yet. The
guide was tested with stand-ins. With coor `v0.1.25`, the lines with `--dry-run` were run, and they
make no call to Cloudflare. coor itself says that its deploy was tested only against a copy of the
Cloudflare API, and that a first deploy should go to a **test account**. If something here does not
fit your version, the
[install guide](https://github.com/NeoTech/agent-swarm/blob/main/docs/install.md) and the
[admin guide](https://github.com/NeoTech/agent-swarm/blob/main/docs/admin-guide.md) of coor are
right.

Four rules for secrets:

- Type or paste them only into the files and hidden prompts below. Never into a command line, a
  chat, an issue or a log.
- These steps are for a person. Do not let an agent do them.
- Files with secrets have mode 600.
- An admin login is never the login of an agent.

## 1. Account

1. Sign up at [dash.cloudflare.com](https://dash.cloudflare.com) and confirm your email address.
   Workers Free is enough to start. You need no domain and no website plan.
2. Open **Workers & Pages** once. Cloudflare then gives you a `workers.dev` name. Copy the
   **Account ID** from that page.

## 2. First sign-in for coor

1. Open **My Profile** > **API Tokens** > **Create Token**. Take the template **Create Additional
   Tokens**, keep **API Tokens Write**, and let it end soon, for example tomorrow. This is the
   bootstrap token: coor uses it once, to make a smaller one.
2. Make the file for it:

       umask 077
       mkdir -p ~/.coor && chmod 700 ~/.coor
       touch ~/.coor/cloudflare.json && chmod 600 ~/.coor/cloudflare.json

   Open it in an editor and write this, with your two values in place of the words in `< >`:

       [
         {
           "name": "broker",
           "kind": "bootstrap",
           "account_id": "<account ID>",
           "api_token": "<bootstrap token>"
         }
       ]

3. Let coor make its deploy token. `--dry-run` only shows the calls:

       coor admin cloudflare init --account broker --dry-run
       coor admin cloudflare init --account broker

   The new token can only write Workers of this account, and ends after 90 days.

## 3. The broker

Use the release that you have. `coor --version` shows it:

    coor install --account broker --release v0.1.25 --dry-run
    coor install --account broker --release v0.1.25

This works only after step 2; before it, coor says `no deploy credential`. If `gh` is on the machine,
log in with it first (`gh auth login`): coor uses it to check who built the release.

It prints the address of the broker, `https://coor-broker.<your name>.workers.dev`. See if it
answers:

    curl https://coor-broker.<your name>.workers.dev/health

## 4. The admin login

`coor install` wrote the admin secret to `~/.coor/credentials-admin`. It gets a folder of its own, so
that no agent and no daily command uses it. homebase asks for the address and the repository, and
does this. By hand it is:

    mkdir -m 700 ~/.coor/broker-admin
    install -m 600 ~/.coor/credentials-admin ~/.coor/broker-admin/credentials

and a file `~/.coor/broker-admin/config.toml`. The channel is your repository:

    worker_url = "https://coor-broker.<your name>.workers.dev"
    channel = "OWNER/REPOSITORY"

The same two lines go into `~/.coor/config.toml`. The agents find the broker there.

**Keep a safe copy of `credentials-admin`**, for example in a password manager. Without it you can
update the broker only with a new secret, and the old one stops.

This is enough to make agents. The guide finds the admin login by itself. With commands:

    homebase worker add anna ben --profile claude --admin-home ~/.coor/broker-admin

## 5. GitHub sign-in

With it, people who may push to the repository get their tokens themselves. You need it for
`coor join`, and for workers without the admin login. homebase does not do this step for you.

1. In GitHub, open **Settings** > **Developer settings** > **OAuth Apps** > **New OAuth App**.
2. Give it a name. **Homepage URL** and **Authorization callback URL** are both the address of the
   broker.
3. Select **Enable Device Flow** and register it.
4. Make a client secret. Then run this, and paste the client ID and the secret at its hidden
   prompts:

       coor admin login setup --account broker

5. Switch it on for the repository, and see if it is on:

       coor admin login on OWNER/REPOSITORY --home ~/.coor/broker-admin
       coor admin login status OWNER/REPOSITORY --home ~/.coor/broker-admin

6. So that `coor join` finds the broker, add a file `.coor.toml` to the default branch of the
   repository:

       worker_url = "https://coor-broker.<your name>.workers.dev"

### Private repositories

`coor join` works only for a public repository. For a private one, a person connects with

    coor login --channel OWNER/REPOSITORY --private-repo --worker-url <address of the broker>

GitHub then asks for access to all your private repositories; coor needs that to see your rights.
For the workers, use tokens from the admin login: `--admin-home`, or a yes to that question.

## 6. Tidy up

    coor admin cloudflare init --account broker --revoke-bootstrap

This ends the bootstrap token. Write down when the other tokens end: the deploy token and the
tokens of the agents each live 90 days if you say nothing else.

## Update

The broker first, then the servers. On the machine with the admin login:

    cargo install --locked --git https://github.com/NeoTech/homebase
    homebase update coor
    coor --version
    coor install --account broker --release vX.Y.Z
    homebase check

`vX.Y.Z` is what `coor --version` says: `coor` and the broker must have the same version for the
deploy, so on this machine the program comes first. On all other servers, run `homebase update coor`
after the broker. If the new broker is bad: `coor install --account broker --rollback`.

## Is the free plan enough?

It depends on how much your agents talk. The documents of coor name 100,000 requests a day for
the free plan. Look at the numbers in the dashboard after some normal days, and change to the paid
plan before you reach a limit: at the limit, requests fail.
