//! The parts of the speed benchmark, except qBittorrent: each ignored test is one program, started by
//! a script with environment variables and doing nothing without them. Each prints one JSON line when
//! it is ready or done. Everything stays on loopback. Build with --release.
#![cfg(windows)]

#[path = "speed/data.rs"]
mod data;
#[path = "speed/difficult.rs"]
mod difficult;
#[path = "speed/forwarder.rs"]
mod forwarder;
#[path = "speed/seeders.rs"]
mod seeders;
#[path = "speed/swarm.rs"]
mod swarm;
#[path = "support/web_server.rs"]
mod web_server;

use std::env;
use std::fs;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use mmagnet::config::Config;
use mmagnet::gate::defender::Defender;
use mmagnet::worker::ipc::{Client, Request, Response, Source};
use mmagnet::worker::queue::JobState;
use mmagnet::worker::{self, Network, Notifier, Options, VpnSources};
use serde_json::{Value, json};
use web_server::{Answers, WebServer};

/// The folder with the data and its .torrent: written by `make`, read by `seeders` and `web_server`.
const DATA: &str = "MMAGNET_SPEED_DATA";
/// `make`: the size of the data.
const MIB: &str = "MMAGNET_SPEED_MIB";
/// `make`, optional: the address that `web_server` printed, to become the torrent's web seed.
const WEB_SEED: &str = "MMAGNET_SPEED_WEB_SEED";
/// `seeders` and `difficult_seeders`: how many.
const SEEDERS: &str = "MMAGNET_SPEED_SEEDERS";
/// `seeders`, optional: the upload limit of each, in KiB per second.
const UPLOAD_KIB: &str = "MMAGNET_SPEED_UPLOAD_KIB";
/// `seeders`, optional: how late everything arrives, in each direction.
const DELAY_MS: &str = "MMAGNET_SPEED_DELAY_MS";
/// `web_server`: how it answers, `exact` for the benchmark.
const ANSWERS: &str = "MMAGNET_SPEED_ANSWERS";
/// `worker`: the only peers, separated by commas, or `none`.
const PEERS: &str = "MMAGNET_SPEED_PEERS";
/// `download`: the .torrent file.
const TORRENT: &str = "MMAGNET_SPEED_TORRENT";

/// `swarm`: the file that gets what happens to the torrent.
const LOG: &str = "MMAGNET_SPEED_LOG";

/// How often `download` asks, and how often it tries to reach a worker that is starting.
const POLL: Duration = Duration::from_millis(50);
/// Far longer than any scenario takes.
const LIMIT: Duration = Duration::from_secs(30 * 60);

#[tokio::test]
#[ignore = "a part of the speed benchmark"]
async fn make() {
    let Some(mib) = number(MIB) else {
        return;
    };
    let web_seed = env::var(WEB_SEED).ok();
    let made = data::make(&folder(), mib, web_seed).await;
    report(&json!({ "torrent": made, "bytes": mib << 20 }));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a part of the speed benchmark"]
async fn seeders() {
    let Some(count) = number(SEEDERS) else {
        return;
    };
    let count = u8::try_from(count).expect("few enough for one loopback address each");
    let upload_kib = number(UPLOAD_KIB).map(|kib| u32::try_from(kib).expect("upload limit"));
    let delay = number(DELAY_MS).map(Duration::from_millis);
    let (addresses, _sessions) = seeders::start(&folder(), count, upload_kib, delay).await;
    report(&json!({ "peers": addresses }));
    wait_for_end_of_input();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a part of the speed benchmark"]
async fn difficult_seeders() {
    let Some(count) = number(SEEDERS) else {
        return;
    };
    let count = u8::try_from(count).expect("few enough for one loopback address each");
    let addresses = seeders::difficult(&folder(), count).await;
    report(&json!({ "peers": addresses }));
    wait_for_end_of_input();
}

#[test]
#[ignore = "a part of the speed benchmark"]
fn web_server() {
    let Ok(answers) = env::var(ANSWERS) else {
        return;
    };
    let answers: Answers = answers.parse().expect("answers");
    let server = WebServer::start(folder(), answers);
    report(&json!({ "url": server.url() }));
    wait_for_end_of_input();
    // Shows where the data came from.
    let asked = server.asked();
    let bytes: u64 = asked
        .iter()
        .map(|asked| (asked.last + 1).saturating_sub(asked.first))
        .sum();
    let mut paths: Vec<_> = asked.iter().map(|asked| asked.path.as_str()).collect();
    paths.sort_unstable();
    paths.dedup();
    report(&json!({ "requests": asked.len(), "bytes": bytes, "paths": paths }));
}

#[test]
#[ignore = "a part of the speed benchmark"]
fn worker() {
    let Ok(peers) = env::var(PEERS) else {
        return;
    };
    let peers = peers
        .split(',')
        .filter(|peer| *peer != "none")
        .map(|peer| peer.parse::<SocketAddr>().expect("peer address"))
        .collect();
    let config = separate_install();
    let options = Options {
        scanner: || Defender,
        scan_patience: LIMIT,
        network: Network::Peers(peers),
        vpn: VpnSources::this_pc(),
        trash: |_| Err(io::Error::other("tests never use the Recycle Bin")),
        // Silent in an install that MMAGNET_HOME moved.
        notifier: Notifier::this_pc(),
        awake: mmagnet::worker::Awake(std::sync::Arc::new(|| None)),
        idle_timeout: Duration::from_secs(60),
        program: PathBuf::new(),
    };
    report(&json!({ "pid": std::process::id() }));
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(worker::run(config, options))
        .expect("worker");
}

#[test]
#[ignore = "a part of the speed benchmark"]
fn download() {
    let Some(torrent) = env::var_os(TORRENT) else {
        return;
    };
    let torrent = fs::read(torrent).expect("read the torrent");
    let mut client = connect(&separate_install());

    let added = Instant::now();
    let request = Request::Add {
        source: Source::Torrent(torrent),
        files: None,
        origin: None,
    };
    let id = match send(&mut client, &request) {
        Response::Added { id } => id,
        other => panic!("not added: {other:?}"),
    };
    let mut downloaded = None;
    let job = loop {
        let Response::Jobs(jobs) = send(&mut client, &Request::List) else {
            panic!("no list");
        };
        let now = added.elapsed();
        let status = jobs.into_iter().find(|status| status.job.id == id);
        let job = status.expect("listed").job;
        if !matches!(
            job.state,
            JobState::Queued | JobState::Fetching | JobState::Downloading
        ) {
            downloaded.get_or_insert(now);
        }
        if job.state.is_final() {
            break job;
        }
        assert!(now < LIMIT, "too slow: {job:?}");
        thread::sleep(POLL);
    };
    let ended = added.elapsed();
    // Random data passes no file type check, so `held` is the usual end.
    assert!(
        matches!(job.state, JobState::Held | JobState::Done),
        "{job:?}"
    );
    report(&json!({
        "downloaded_ms": downloaded.expect("ended").as_millis(),
        "ended_ms": ended.as_millis(),
        "state": job.state,
    }));
}

#[test]
#[ignore = "a part of the swarm benchmark"]
fn swarm() {
    let Some(log) = env::var_os(LOG) else {
        return;
    };
    let torrent = env::var_os(TORRENT).expect(TORRENT);
    swarm::run(separate_install(), torrent.into(), log.into());
}

/// The install that MMAGNET_HOME names. Without it this would be the user's own.
fn separate_install() -> Config {
    assert!(
        env::var_os("MMAGNET_HOME").is_some(),
        "MMAGNET_HOME must name a folder for the benchmark"
    );
    Config::load().expect("config")
}

fn connect(config: &Config) -> Client {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match Client::connect(config) {
            Ok(client) => return client,
            Err(e) => assert!(Instant::now() < deadline, "no worker: {e}"),
        }
        thread::sleep(POLL);
    }
}

fn send(client: &mut Client, request: &Request) -> Response {
    client.request(request).expect("reply").expect("accepted")
}

fn folder() -> PathBuf {
    env::var_os(DATA).expect(DATA).into()
}

fn number(variable: &str) -> Option<u64> {
    let text = env::var(variable).ok()?;
    Some(text.parse().expect(variable))
}

/// On a line of its own, whatever the test harness has printed before.
fn report(line: &Value) {
    println!("\n{line}");
}

/// How the script ends a program that serves: it closes the standard input, also by dying.
fn wait_for_end_of_input() {
    io::copy(&mut io::stdin().lock(), &mut io::sink()).expect("read standard input");
}
