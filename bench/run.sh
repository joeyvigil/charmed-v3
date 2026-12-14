#!/usr/bin/env bash
# The load test. See bench/README.md.
#   bench/run.sh up       build and start the test copy (on port 8200, separate from your own site)
#   bench/run.sh seed     fill its database with made-up members (MEMBERS=100000 SESSIONS=5000)
#   bench/run.sh load     run the load generator (settings in bench/load/src/main.rs)
#   bench/run.sh down     stop it; add -v to remove its database too: `bench/run.sh down -v`
set -euo pipefail
cd "$(dirname "$0")"
db=postgres://charmed:charmed@127.0.0.1:5434/charmed_bench

case ${1:-} in
up)
    docker compose up -d --build --wait
    ;;
seed)
    mkdir -p data
    {
        echo "create temporary table places (i int generated always as identity primary key, name text, lat float8, lon float8);"
        echo "copy places (name, lat, lon) from stdin;"
        cat ../api/src/places.tsv
        echo '\.'
        cat seed.sql
    } | psql -q "$db" -v members="${MEMBERS:-100000}" -v sessions="${SESSIONS:-5000}"
    psql -qAt -F $'\t' "$db" -c "select token, member, array_to_string(partners, ',') from bench_sessions order by n" \
        >data/sessions.tsv
    echo "$(wc -l <data/sessions.tsv) logged-in members written to bench/data/sessions.tsv"
    ;;
load)
    # Each connection is an open file, and WS can be in the thousands.
    ulimit -n "$(ulimit -Hn)"
    cargo build --release --quiet --manifest-path load/Cargo.toml
    CONTAINERS="app=$(docker compose ps -q --no-trunc app) db=$(docker compose ps -q --no-trunc db)" \
        SESSIONS=data/sessions.tsv taskset -c "${LOAD_CPUS:-0-2}" load/target/release/charmed-load
    ;;
down)
    shift
    docker compose down "$@"
    ;;
*)
    sed -n '2,7p' "$0"
    exit 1
    ;;
esac
