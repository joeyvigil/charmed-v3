# The server

One Vultr server in Dallas (1 CPU, 1 GB, Debian 13, automatic backups on) runs Postgres, the app and Caddy with Docker
Compose, in `/srv/charmed`. It answers at **https://charmed.lol**; `www` and the old test address `v3` forward there. The demo is at **https://demo.charmed.lol**.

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

`/srv/charmed/.env` holds the database passwords (made on the server) and `RESEND_API_KEY`. Don't print them.

## Going back to the previous version

```sh
docker tag charmed-app:previous charmed-app:latest && docker compose up -d app
```

A migration that already ran stays. Write migrations that only add, so the previous version keeps working with them.

## Updates

Debian's security updates install themselves, and the server restarts at 09:30 UTC when one needs it. Every Sunday
`charmed-update` fetches fixes for Postgres 19 and Caddy 2. The site is down for a moment when any of these happens.

## Backups

- **Vultr** copies the whole server every day.
- **Every night at 09:00 UTC** `charmed-backup` saves the database to `/srv/charmed/backups`, keeping 14 days. Not yet
  copied anywhere off the server.

To restore one into a scratch database and look at it:

```sh
docker compose exec -T db createdb -U charmed restore_check
docker compose exec -T db pg_restore -U charmed -d restore_check --exit-on-error < backups/charmed-YYYY-MM-DD.dump
```

## The demo

The same program again, with `DEMO=true`, its own database login and at most 200 MB and a third of the CPU. Visitors
sign in with what's already in the form, and each gets a copy of one made-up member for a day (`api/src/demo.rs`). It
sends no email and isn't backed up. To switch it off: `docker compose stop demo` (the next deploy starts it again).

Once, before the first deploy that has it, in `/srv/charmed` (the password is `DEMO_POSTGRES_PASSWORD` in `.env`):

```sh
docker compose exec -T db psql -U charmed -c "create role demo login password '...'" \
  -c "create database charmed_demo owner demo" -c "alter role demo set statement_timeout = '10s'" \
  -c "revoke connect on database charmed from public"
```

Once it runs, fill it. Doing this again later replaces everyone in it:

```sh
dev/seed.py --demo /tmp/demo       # on your own computer; then copy the folder to the server
sudo install -m 644 -o 65534 -g 65534 demo/photos/* /srv/charmed/demo-photos/
docker compose exec -T db psql -v ON_ERROR_STOP=1 -q -U charmed -c 'set role demo' -f - charmed_demo < demo/demo.sql
```

## A new server

`setup.sh` sets one up at first boot: pass it as Vultr's "user data", with `@ADMIN_KEY@` and `@DEPLOY_KEY@` replaced
by public SSH keys. Then put the Resend key in `/srv/charmed/.env`, make the demo's database, point DNS at the server,
set the three values above and run the workflow.
