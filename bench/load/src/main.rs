//! Load generator for the test copy of Charmed in bench/compose.yml. See bench/README.md.
//!
//! Sends requests at a fixed rate, in steps that grow until one misses the target, like scaling-test's bench/step.sh.
//! A request's time counts from when it was due, not from when it went out, so a slow server can't hide a queue.
//!
//! Env:
//!   TARGET=http://127.0.0.1:8200   the site
//!   SESSIONS=bench/data/sessions.tsv   token, member id and comma separated partner ids, one member a line
//!   MIX=browse                      browse (a mix like real use), or one of: me unread search profile inbox thread send
//!   START=20 FACTOR=1.4 MAX_RATE=   first rate (requests a second), growth per step, highest rate to try
//!   STEP=20 WARMUP=10               seconds per step, and at the first rate before measuring
//!   SLO_MS=50                       a step passes if its p99 is within this, under 1% fail, and 95% of the rate is met
//!   CONNECTIONS=256                 most requests at once
//!   WS=0                            WebSockets to hold open throughout, as members with a page open
//!   CONTAINERS="app=ID db=ID"       Docker containers to report CPU and memory for
//!   REMOTE="ssh -p 2222 admin@HOST" read those containers' numbers on another machine, through this command
//!   INSECURE=1                      accept any HTTPS certificate, for a test server with no domain name

use std::{
    collections::BTreeMap,
    env,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use futures_util::StreamExt;
use hdrhistogram::Histogram;
use tokio::{
    sync::Semaphore,
    time::{Instant, sleep, sleep_until},
};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind {
    Me,
    Unread,
    Search,
    Profile,
    Inbox,
    Thread,
    Send,
}

const KINDS: [(Kind, &str); 7] = [
    (Kind::Me, "me"),
    (Kind::Unread, "unread"),
    (Kind::Search, "search"),
    (Kind::Profile, "profile"),
    (Kind::Inbox, "inbox"),
    (Kind::Thread, "thread"),
    (Kind::Send, "send"),
];

fn name(kind: Kind) -> &'static str {
    KINDS.iter().find(|(k, _)| *k == kind).unwrap().1
}

/// What members do, roughly: every page asks who you are and for the unread number, and most time goes to
/// looking through people and reading conversations.
fn mix(which: &str) -> Vec<(Kind, u32)> {
    if which == "browse" {
        return vec![
            (Kind::Me, 10),
            (Kind::Unread, 15),
            (Kind::Search, 20),
            (Kind::Profile, 20),
            (Kind::Inbox, 10),
            (Kind::Thread, 15),
            (Kind::Send, 10),
        ];
    }
    let kind = KINDS
        .iter()
        .find(|(_, n)| *n == which)
        .unwrap_or_else(|| panic!("MIX must be browse or one of the request kinds, not {which}"));
    vec![(kind.0, 1)]
}

struct Session {
    token: String,
    partners: Vec<String>,
}

struct Shared {
    client: reqwest::Client,
    target: String,
    sessions: Vec<Session>,
    /// Everyone someone has talked to: people to look at.
    people: Vec<String>,
    mix: Vec<(Kind, u32)>,
}

const WORDS: [&str; 6] = ["stardew", "zelda", "austin", "hades", "pokemon", "chicago"];
const GAMES: [&str; 5] = ["Stardew Valley", "Hades", "Minecraft", "Elden Ring", "Animal Crossing"];

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn search_query() -> String {
    match fastrand::u32(0..100) {
        0..40 => String::new(),
        40..60 => format!("miles={}", [25, 50, 100][fastrand::usize(0..3)]),
        60..75 => "gender=Woman&youngest=25&oldest=35".into(),
        75..85 => format!("q={}", WORDS[fastrand::usize(0..WORDS.len())]),
        85..95 => format!("shelf=games:{}", encode(GAMES[fastrand::usize(0..GAMES.len())])),
        _ => "from=24".into(),
    }
}

impl Shared {
    fn pick(&self) -> (Kind, reqwest::RequestBuilder) {
        let total: u32 = self.mix.iter().map(|(_, w)| w).sum();
        let mut roll = fastrand::u32(0..total);
        let kind = self
            .mix
            .iter()
            .find(|(_, w)| {
                if roll < *w {
                    true
                } else {
                    roll -= w;
                    false
                }
            })
            .unwrap()
            .0;
        let session = loop {
            let s = &self.sessions[fastrand::usize(0..self.sessions.len())];
            if !s.partners.is_empty() || !matches!(kind, Kind::Thread | Kind::Send) {
                break s;
            }
        };
        let partner = || &session.partners[fastrand::usize(0..session.partners.len())];
        let url = |path: String| format!("{}/api{path}", self.target);
        let c = &self.client;
        let request = match kind {
            Kind::Me => c.get(url("/me".into())),
            Kind::Unread => c.get(url("/messages/unread".into())),
            Kind::Search => c.get(url(format!("/people?{}", search_query()))),
            Kind::Profile => c.get(url(format!("/people/{}", self.people[fastrand::usize(0..self.people.len())]))),
            Kind::Inbox => c.get(url("/messages".into())),
            Kind::Thread => c.get(url(format!("/messages/{}", partner()))),
            Kind::Send => c
                .post(url(format!("/messages/{}", partner())))
                .header("content-type", "application/json")
                .body(r#"{"body":"Load test: want to play something tonight?"}"#),
        };
        (kind, request.header("cookie", format!("session={}", session.token)))
    }
}

#[derive(Default)]
struct Tally {
    times: Mutex<BTreeMap<Kind, Histogram<u64>>>,
    failed: AtomicU64,
    limited: AtomicU64,
    statuses: Mutex<BTreeMap<String, u64>>,
}

impl Tally {
    fn record(&self, kind: Kind, micros: u64) {
        let mut times = self.times.lock().unwrap();
        let h = times.entry(kind).or_insert_with(|| Histogram::new_with_bounds(1, 120_000_000, 3).unwrap());
        h.saturating_record(micros.max(1));
    }
}

/// CPU and memory of a Docker container, from its cgroup.
struct Container {
    label: String,
    dir: String,
}

/// Reads a file here, or on the machine REMOTE reaches.
fn read(path: &str) -> Option<String> {
    match env::var("REMOTE").ok().filter(|r| !r.is_empty()) {
        None => std::fs::read_to_string(path).ok(),
        Some(remote) => {
            let out = std::process::Command::new("sh").arg("-c").arg(format!("{remote} cat {path}")).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        }
    }
}

impl Container {
    fn cpu_micros(&self) -> u64 {
        read(&format!("{}/cpu.stat", self.dir))
            .and_then(|s| s.lines().find_map(|l| l.strip_prefix("usage_usec ")?.parse().ok()))
            .unwrap_or(0)
    }
    fn memory_mb(&self) -> u64 {
        read(&format!("{}/memory.current", self.dir)).and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0)
            / 1_048_576
    }
}

fn containers() -> Vec<Container> {
    env::var("CONTAINERS")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|pair| {
            let (label, id) = pair.split_once('=')?;
            ["/sys/fs/cgroup/system.slice/docker-{}.scope", "/sys/fs/cgroup/docker/{}"]
                .iter()
                .map(|p| p.replace("{}", id))
                .find(|d| read(&format!("{d}/cpu.stat")).is_some())
                .map(|dir| Container { label: label.into(), dir })
                .or_else(|| {
                    eprintln!("can't find the cgroup of {label}; its CPU won't be shown");
                    None
                })
        })
        .collect()
}

struct Step {
    achieved: f64,
    p50: f64,
    p99: f64,
    max: f64,
    failed: f64,
    limited: u64,
    by_kind: Vec<(Kind, u64, f64, f64)>,
    statuses: BTreeMap<String, u64>,
}

async fn run(shared: &Arc<Shared>, rate: f64, seconds: f64, connections: usize) -> Step {
    let tally = Arc::new(Tally::default());
    let gate = Arc::new(Semaphore::new(connections));
    let count = (rate * seconds).round() as u64;
    let start = Instant::now();
    let mut tasks = Vec::with_capacity(count as usize);
    for i in 0..count {
        let due = start + Duration::from_secs_f64(i as f64 / rate);
        sleep_until(due).await;
        let (kind, request) = shared.pick();
        let (tally, gate) = (tally.clone(), gate.clone());
        tasks.push(tokio::spawn(async move {
            let _turn = gate.acquire().await.unwrap();
            let answer = request.timeout(Duration::from_secs(30)).send().await;
            let status = match answer {
                Ok(r) => {
                    let s = r.status();
                    let read = r.bytes().await.is_ok();
                    if read { s.as_u16().to_string() } else { "body failed".into() }
                }
                Err(e) if e.is_timeout() => "timeout".into(),
                Err(_) => "connection failed".into(),
            };
            let micros = due.elapsed().as_micros() as u64;
            match status.as_str() {
                "200" | "201" | "204" => tally.record(kind, micros),
                "429" => {
                    tally.limited.fetch_add(1, Relaxed);
                }
                _ => {
                    tally.failed.fetch_add(1, Relaxed);
                    tally.record(kind, micros);
                    *tally.statuses.lock().unwrap().entry(format!("{} {status}", name(kind))).or_default() += 1;
                }
            }
        }));
    }
    for t in tasks {
        let _ = t.await;
    }
    let elapsed = start.elapsed().as_secs_f64();
    let times = tally.times.lock().unwrap();
    let mut all = Histogram::<u64>::new_with_bounds(1, 120_000_000, 3).unwrap();
    for h in times.values() {
        all.add(h).unwrap();
    }
    let ms = |v: u64| v as f64 / 1000.0;
    Step {
        achieved: count as f64 / elapsed,
        p50: ms(all.value_at_quantile(0.5)),
        p99: ms(all.value_at_quantile(0.99)),
        max: ms(all.max()),
        failed: tally.failed.load(Relaxed) as f64 / count.max(1) as f64,
        limited: tally.limited.load(Relaxed),
        by_kind: times
            .iter()
            .map(|(k, h)| (*k, h.len(), ms(h.value_at_quantile(0.5)), ms(h.value_at_quantile(0.99))))
            .collect(),
        statuses: tally.statuses.lock().unwrap().clone(),
    }
}

/// Holds WebSockets open the way pages do, reading whatever comes so pings get answered.
async fn open_sockets(shared: &Arc<Shared>, count: usize) -> Arc<AtomicU64> {
    let open = Arc::new(AtomicU64::new(0));
    let ws = shared.target.replacen("http", "ws", 1) + "/api/live";
    let origin = shared.target.clone();
    let gate = Arc::new(Semaphore::new(64));
    for i in 0..count {
        let session = &shared.sessions[i % shared.sessions.len()];
        let mut request = ws.as_str().into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("session={}", session.token).parse().unwrap());
        let (open, permit) = (open.clone(), gate.clone().acquire_owned().await.unwrap());
        tokio::spawn(async move {
            let connected = tokio_tungstenite::connect_async(request).await;
            drop(permit);
            match connected {
                Ok((mut socket, _)) => {
                    open.fetch_add(1, Relaxed);
                    while let Some(Ok(_)) = socket.next().await {}
                    open.fetch_sub(1, Relaxed);
                }
                Err(e) => eprintln!("WebSocket failed: {e}"),
            }
        });
    }
    sleep(Duration::from_secs(2)).await;
    open
}

fn var<T: std::str::FromStr>(key: &str, default: &str) -> T {
    env::var(key).unwrap_or_else(|_| default.into()).parse().ok().unwrap_or_else(|| panic!("{key} isn't valid"))
}

#[tokio::main]
async fn main() {
    let target: String = var("TARGET", "http://127.0.0.1:8200");
    let file: String = var("SESSIONS", "bench/data/sessions.tsv");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("can't read {file}: {e}"));
    let sessions: Vec<Session> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let token = parts.next()?.to_string();
            let _member = parts.next()?;
            let partners = parts.next().unwrap_or("").split(',').filter(|p| !p.is_empty()).map(String::from).collect();
            Some(Session { token, partners })
        })
        .collect();
    let mut people: Vec<String> = sessions.iter().flat_map(|s| s.partners.clone()).collect();
    people.sort();
    people.dedup();
    let which: String = var("MIX", "browse");
    let connections: usize = var("CONNECTIONS", "256");
    let shared = Arc::new(Shared {
        client: reqwest::Client::builder()
            .pool_max_idle_per_host(connections)
            .tcp_nodelay(true)
            .tls_danger_accept_invalid_certs(var::<String>("INSECURE", "") == "1")
            .build()
            .unwrap(),
        target,
        sessions,
        people,
        mix: mix(&which),
    });
    let containers = containers();
    let usage = |label: &str| {
        containers.iter().map(|c| format!("{label}{} {} MB", c.label, c.memory_mb())).collect::<Vec<_>>().join(", ")
    };

    let ws: usize = var("WS", "0");
    let _sockets = if ws > 0 {
        println!("before WebSockets: {}", usage(""));
        let open = open_sockets(&shared, ws).await;
        println!("{} WebSockets open: {}", open.load(Relaxed), usage(""));
        Some(open)
    } else {
        None
    };

    let (start, factor, step, warmup, slo): (f64, f64, f64, f64, f64) =
        (var("START", "20"), var("FACTOR", "1.4"), var("STEP", "20"), var("WARMUP", "10"), var("SLO_MS", "50"));
    let max_rate: f64 = var("MAX_RATE", "1e9");
    println!("mix {which}, {} logged-in members, {} people to look at", shared.sessions.len(), shared.people.len());
    if warmup > 0.0 {
        run(&shared, start, warmup, connections).await;
    }
    let mut rate = start;
    let mut capacity = None;
    while rate <= max_rate * 1.0001 {
        let cpu_before: Vec<u64> = containers.iter().map(|c| c.cpu_micros()).collect();
        let began = Instant::now();
        let s = run(&shared, rate, step, connections).await;
        let secs = began.elapsed().as_secs_f64();
        let cpu: Vec<String> = containers
            .iter()
            .zip(cpu_before)
            .map(|(c, before)| {
                format!("{} {:.0}% {} MB", c.label, (c.cpu_micros() - before) as f64 / secs / 10_000.0, c.memory_mb())
            })
            .collect();
        let pass = s.p99 <= slo && s.failed < 0.01 && s.achieved >= rate * 0.95;
        println!(
            "{:>7.0}/s  got {:>7.0}/s  p50 {:>7.1} ms  p99 {:>8.1} ms  max {:>8.1} ms  failed {:.2}%  limited {}  | {}  {}",
            rate,
            s.achieved,
            s.p50,
            s.p99,
            s.max,
            s.failed * 100.0,
            s.limited,
            cpu.join(", "),
            if pass { "pass" } else { "FAIL" }
        );
        if shared.mix.len() > 1 || !pass {
            let kinds: Vec<String> =
                s.by_kind.iter().map(|(k, n, p50, p99)| format!("{} {n} p50 {p50:.1} p99 {p99:.1}", name(*k))).collect();
            println!("           {}", kinds.join(" | "));
        }
        if !s.statuses.is_empty() {
            println!("           failures: {:?}", s.statuses);
        }
        if !pass {
            break;
        }
        capacity = Some(rate);
        rate *= factor;
    }
    match capacity {
        Some(c) => println!("capacity: {c:.0} requests a second within {slo} ms"),
        None => println!("capacity: below {start} requests a second within {slo} ms"),
    }
}
