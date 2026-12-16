# Charmed

A dating site where you meet people who love the games you love: video games, board games, sports and more. No swiping: you find people by what they play, look at their
profile, and say hi. This is the third version, rebuilt to run on one small server.

| Part | Made with |
|---|---|
| `api/` | Rust, Axum, sqlx |
| `web/` | React, TypeScript, Vite |
| Database | Postgres 19 |

**Working now:** sign up, confirm your email, log in, set up your profile with photos, search for people with filters and distance,
message each other (first messages go to Requests), report and block.
Admins review reports at `/admin`. With `DEMO=true` it's the demo at demo.charmed.lol (`deploy/README.md`). Forgot password, change password and delete account work.
Email goes through Resend when `RESEND_API_KEY` is set (in `.env`, which git ignores); without it, emails are printed
to the app's log. Members get an email when someone writes while they're away (they can turn it off), admins when
there are new reports. Made-up addresses (example.com, .invalid, .test) are always only printed.
Appearance (Charmed, Dark or Match my device) is on the Account page and saved on the account.
Draft terms, privacy and safety pages are at `/terms`, `/privacy` and `/safety`; their blanks are in `web/src/site.ts`.
**Next:** the server.

## Run it

You need Docker. This builds everything and starts the site at http://localhost:8100:

```sh
docker compose --profile app up -d --build
dev/seed.py                                  # adds 8 made-up people (needs Python)
docker compose --profile app logs app        # emails are printed here, including the link to confirm yours
```

## Work on it

You also need Rust and Node. Stop the packaged site first, because it uses the same port as the API:

```sh
docker compose --profile app stop app
docker compose up -d db
cd api && cargo run          # API on port 8100, creates the tables
cd web && npm install && npm run dev    # site on http://localhost:5173, updates as you type
```

Tests:

```sh
cd api && DATABASE_URL=postgres://charmed:charmed@127.0.0.1:5433/charmed_dev cargo test
cd web && npm test && npm run build
cd web && npm run walk       # uses the running site in a real browser, like a new member would
```

Each API test makes its own empty database, so your development data is safe.

The load test runs a copy of the site with 100,000 made-up members, on one CPU like the server: see `bench/README.md`.

The server, deploying through GitHub Actions, getting in and backups: see `deploy/README.md`.

## Good to know

- With an `https://` address (on the server) the API refuses to start without a Resend key, so emails can't silently go
  nowhere.
- Only the age leaves the API, never the birthdate. Profiles need a login.
- Passwords are hashed with Argon2. Login and email tokens are stored only as hashes.
- Photos are resized and stripped of hidden data such as location. They're kept in `data/photos` for now. Anyone who has a
  photo's address can open it, but the addresses are random and only members see them.
- To make someone an admin (there's no button for it, on purpose):
  `docker compose exec db psql -U charmed charmed_dev -c "update users set is_admin = true where email = 'them@example.com'"`
- Cities come from `api/src/places.tsv`, made by `dev/places.py` from public US Census files. Distances are between
  cities. The site never asks for anyone's location.
- The settings and their defaults are in `api/src/config.rs`.
- `web/src/themes.json` holds the 50 profile themes plus the default. `mockups/themes.py` made it and checks that text is readable.
- `mockups/` holds the design mock-ups the site is built from.
