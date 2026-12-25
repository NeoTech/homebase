# Your own broker on Cloudflare

Agents talk to each other over a broker. It is a small program (a Worker) in your own Cloudflare
account. You need one for the whole team, not one for each server. If your team has one, you only
need `coor join OWNER/REPOSITORY --interactive`.

`coor` does the work; this page gives the order. If something here does not fit your version, the
[install guide](https://github.com/NeoTech/agent-swarm/blob/main/docs/install.md) and the
[admin guide](https://github.com/NeoTech/agent-swarm/blob/main/docs/admin-guide.md) of coor are
right. They say that a first deploy should go to a test account.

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

   Open it in an editor and write:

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

Use the release that you have (`coor --version`), for example `v0.1.20`:

    coor install --account broker --release v0.1.20 --dry-run
    coor install --account broker --release v0.1.20

It prints the address of the broker, `https://coor-broker.<your name>.workers.dev`. See if it
answers:

    curl https://coor-broker.<your name>.workers.dev/health

## 4. The admin login

`coor install` wrote the admin secret to `~/.coor/credentials-admin`. Give it a folder of its own:

    mkdir -m 700 ~/.coor/broker-admin
    install -m 600 ~/.coor/credentials-admin ~/.coor/broker-admin/credentials

Write `~/.coor/broker-admin/config.toml`. The channel is your repository:

    worker_url = "https://coor-broker.<your name>.workers.dev"
    channel = "OWNER/REPOSITORY"

Put the same two lines into `~/.coor/config.toml`. `homebase workers` finds the broker there.

Keep a safe copy of `credentials-admin`. Without it you can update the broker only with a new
secret, and the old one stops.

This is enough to make agents with tokens from the admin login:

    ./homebase workers --admin-home ~/.coor/broker-admin anna ben

## 5. GitHub sign-in

With it, people who may push to the repository get their tokens themselves. You need it for
`coor join`, and for `homebase workers` without `--admin-home`.

1. In GitHub, open **Settings** > **Developer settings** > **OAuth Apps** > **New OAuth App**.
2. Give it a name. **Homepage URL** and **Authorization callback URL** are both the address of the
   broker.
3. Select **Enable Device Flow** and register it.
4. Make a client secret. Then run this, and paste the client ID and the secret at its hidden
   prompts:

       coor admin login setup --account broker

5. Switch it on for the repository:

       coor admin login on OWNER/REPOSITORY --home ~/.coor/broker-admin

6. So that `coor join` finds the broker, add a file `.coor.toml` to the default branch of the
   repository:

       worker_url = "https://coor-broker.<your name>.workers.dev"

For a private repository, `coor join` does not work. Use
`coor login --channel OWNER/REPOSITORY --private-repo --worker-url <address>`.

## 6. Tidy up

    coor admin cloudflare init --account broker --revoke-bootstrap

This ends the bootstrap token. Write down when the other tokens end: the deploy token and the
tokens of the agents each live 90 days if you say nothing else.

## Update

The broker first, then the servers:

    git pull                                  in the folder of homebase
    ./homebase update coor
    coor install --account broker --release vX.Y.Z
    ./homebase doctor

`coor` and the broker must have the same version for the deploy, so on the admin machine the
program comes first. On all other servers, update after the broker. If the new broker is bad:
`coor install --account broker --rollback`.

## Is the free plan enough?

It depends on how much your agents talk. The documents of coor name 100,000 requests a day for
the free plan. Look at the numbers in the dashboard after some normal days, and change to the paid
plan before you reach a limit: at the limit, requests fail.
