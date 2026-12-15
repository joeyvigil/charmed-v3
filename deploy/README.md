# The server

One Vultr server in Dallas (1 CPU, 1 GB, Debian 13, automatic backups on) runs Postgres, the app and Caddy with Docker
Compose, in `/srv/charmed`. It answers at **https://charmed.lol**; `www` and the old test address `v3` forward there.

## How a change gets there

Pushing to `main` runs `.github/workflows/deploy.yml`: the API and website tests, then it builds the image and sends
it over SSH, with `compose.yml` and `Caddyfile` from this folder. On the server, the deploy key can only run
`charmed-deploy`, which loads the image, starts it (migrations run as the app starts) and waits until it answers. If it
doesn't, the workflow fails and shows the app's log.

The workflow needs, in the repo's settings:
- variable `DEPLOY_HOST`: the server's address
- variable `DEPLOY_KNOWN_HOSTS`: its SSH key, from `ssh-keyscan -p 2222 <address>`
- secret `DEPLOY_SSH_KEY`: the private half of the deploy key

## Getting in

SSH listens on **port 2222** (port 22 is blocked on the owner's work network), with keys only:

```sh
ssh -p 2222 admin@<address>
cd /srv/charmed && docker compose ps      # what's running
docker compose logs --tail 100 app         # the app's log, emails included
```

`admin` can use sudo. If SSH is unreachable, Vultr's web console still works.

`/srv/charmed/.env` holds the database password (made on the server) and `RESEND_API_KEY`. Don't print them.

## Going back to the previous version

```sh
docker tag charmed-app:previous charmed-app:latest && docker compose up -d app
```

A migration that already ran stays. Write migrations that only add, so the previous version keeps working with them.

## Backups

- **Vultr** copies the whole server every day.
- **Every night at 09:00 UTC** `charmed-backup` saves the database to `/srv/charmed/backups`, keeping 14 days. Not yet
  copied anywhere off the server.

To restore one into a scratch database and look at it:

```sh
docker compose exec -T db createdb -U charmed restore_check
docker compose exec -T db pg_restore -U charmed -d restore_check --exit-on-error < backups/charmed-YYYY-MM-DD.dump
```

## A new server

`setup.sh` sets one up at first boot: pass it as Vultr's "user data", with `@ADMIN_KEY@` and `@DEPLOY_KEY@` replaced
by public SSH keys. Then put the Resend key in `/srv/charmed/.env`, point DNS at the server, set the three values
above and run the workflow.
