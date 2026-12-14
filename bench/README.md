# Load test

How much one small server carries, measured the way `~/Projects/scaling-test` did: offer a fixed number of requests a
second, raise it step by step, and stop at the first step that misses the target. A request's time counts from when
it was due, so a server that falls behind can't hide its queue.

The copy of the site here is shaped like the planned server: the app and Postgres share **one CPU** and 1 GB of
memory, 768 MB of it for Postgres. It has its own database of **100,000 made-up members**, 500,000 conversations and 5.9 million messages
(1.7 GB), separate from your development database. Everyone has an address at `bench.invalid`, so no email can reach
anyone.

```sh
bench/run.sh up       # build and start it, on http://localhost:8200
bench/run.sh seed     # fill it (about 10 minutes); MEMBERS=10000 for a smaller one
bench/run.sh load     # measure; settings at the top of bench/load/src/main.rs
bench/run.sh down -v  # stop it and delete its database
```

Examples:

```sh
MIX=search bench/run.sh load                 # only searches
MIX=browse SLO_MS=100 bench/run.sh load      # a mix like real use
WS=10000 MIX=browse bench/run.sh load        # with 10,000 pages open, as members with the site open
```

`BENCH_CPU=2` picks which CPU the copy runs on; the load generator uses `LOAD_CPUS` (default `0-2`).

## Results

Measured on December 14, 2026, with 100,000 members. "Within 50 ms" means 99 of every 100 requests answered in
50 ms or less.

| Alone, requests a second within 50 ms | Before | After |
|---|---|---|
| Who am I | 640 | 1,076 |
| Viewing a profile | 640 | 1,506 |
| Unread number | 320 | 1,157 |
| Conversation list | 80 | 590 |
| Opening a conversation | 80 | 215 |
| Sending a message | 40 | 78 |
| Searching | under 1 (3.8 s each) | 40 |

A mix like real use (searching 20%, profiles 20%, unread 15%, opening conversations 15%, the rest me, the list and
sending) holds **about 220 requests a second within 100 ms**. Before this round it held 30. A page makes a few
requests at once and then none while people read; if that averages one every 10 seconds per member, it's about 2,000
people on the site at once.

At that point the CPU is about 70% busy. Two things limit it now:
- **One slow search holds up everything behind it**, since there is one CPU. Word searches are the costliest:
  about 60 ms in three queries.
- **Messages don't fit in memory.** Opening an old conversation reads its messages from disk, because they're spread
  out across the table. This test opens conversations at random; real members mostly open recent ones, which stay in
  memory.

The cheapest way past both is a server with 2 CPUs and 2 GB.

Open pages each hold a live connection: 10,000 of them took 145 MB, about 11 KB each.

## What changed because of it

- **Search** walks outward from you through a map index (`cube`), and stops once it has a page. Each member's place
  has a tiny extra nudge by join date, so the newest in a city come first without reading the whole city. Only the
  filters you use go into the query, and words and games are kept ready on the profile, with their own indexes. Rare
  words fetch the profiles holding them and sort those; common ones walk outward (`FEW_HOLD_WORDS`).
- **The count** stops at 100 ("100+ people"), and is skipped when a page isn't full. Counting to 1,000 was 40% of all
  database work.
- **Shelves** live in the profile row as JSON (migration 0011), so showing someone no longer reads a second table.
- **Conversations** keep their newest message's id, sender and first 200 characters (0012, 0013). The list, the
  unread number and the email alerts no longer search 5.9 million messages.
- **Logins** are remembered in the app for 5 minutes, so most requests don't ask the database who they're from.
  Logging out, suspending, password changes and deleting an account forget them at once.
- **Opening a conversation** only writes when there's something new to mark read.
- **Alerts** skip their search on days the email allowance is used up; an index on `last_at` makes it 480 ms instead
  of 17 s.
- **Photos** have an index that answers "their photos in order" by itself (0013).
- **Live connections** use 4 KB buffers instead of 128 KB: 2,000 open pages took 301 MB, now 41 MB.
- **Postgres** is told it's on an SSD and has one CPU (`random_page_cost=1.1`, no parallel workers), in both
  `compose.yml` files. Without that it read whole tables for distance searches.
