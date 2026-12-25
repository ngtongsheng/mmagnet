//! The `swarm` part: a worker on the public network that adds one torrent and writes what happens to it
//! into a log, one JSON object per line, until the script ends it.

use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mmagnet::config::Config;
use mmagnet::gate::scanner::{ScanOutcome, Scanner};
use mmagnet::worker::ipc::{Request, Response, Source};
use mmagnet::worker::queue::JobState;
use mmagnet::worker::{self, Network, Notifier, Options, VpnSources};
use serde_json::{Map, Value, json};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

/// The engine's module that runs the peers.
const ENGINE: &str = "librqbit::torrent_state::live";

struct Log {
    file: Mutex<File>,
    started: Instant,
}

impl Log {
    fn write(&self, mut line: Value) {
        line["ms"] = json!(self.started.elapsed().as_millis());
        let mut file = self.file.lock().expect("log");
        writeln!(file, "{line}").expect("write the log");
    }
}

/// Keeps the engine's lines about peers, progress and the end of the download.
struct Recorder(Arc<Log>);

impl Subscriber for Recorder {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target().starts_with(ENGINE) && *metadata.level() <= Level::DEBUG
    }

    fn event(&self, event: &Event<'_>) {
        let mut fields = Fields(Map::new());
        event.record(&mut fields);
        let message = fields.0.get("message").and_then(Value::as_str);
        let kept = message.is_some_and(|message| {
            message == "progress"
                || message == "torrent finished downloading"
                || message.starts_with("error managing peer")
                || message.starts_with("nothing left to do")
        });
        if kept {
            self.0.write(Value::Object(fields.0));
        }
    }

    // Spans carry nothing that is logged.
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

struct Fields(Map<String, Value>);

impl Visit for Fields {
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().to_owned(), value.into());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let text = format!("{value:?}");
        self.0.insert(field.name().to_owned(), text.into());
    }
}

/// The checks after a download are not measured, and a virus scan of a whole image takes minutes and
/// outlives a run that is stopped. So every file stays held.
struct NotScanned;

impl Scanner for NotScanned {
    fn scan(&self, _: &Path) -> ScanOutcome {
        ScanOutcome::Failed("not scanned in the benchmark".to_owned())
    }
}

/// Serves as the worker and, on a thread of its own, adds the torrent as a client does.
pub fn run(config: Config, torrent: PathBuf, log: PathBuf) {
    let log = Arc::new(Log {
        file: Mutex::new(File::create(log).expect("create the log")),
        started: Instant::now(),
    });
    tracing::subscriber::set_global_default(Recorder(log.clone())).expect("one subscriber");
    let torrent = fs::read(torrent).expect("read the torrent");

    let client = config.clone();
    thread::spawn(move || {
        let mut client = super::connect(&client);
        log.write(json!({ "message": "added" }));
        let request = Request::Add {
            source: Source::Torrent(torrent),
            files: None,
            origin: None,
        };
        let added = super::send(&mut client, &request);
        let Response::Added { id } = added else {
            panic!("not added: {added:?}");
        };
        loop {
            let Response::Jobs(jobs) = super::send(&mut client, &Request::List) else {
                panic!("no list");
            };
            let status = jobs.into_iter().find(|status| status.job.id == id);
            let job = status.expect("listed").job;
            if !matches!(
                job.state,
                JobState::Queued | JobState::Fetching | JobState::Downloading
            ) {
                log.write(json!({ "message": "ended", "state": job.state, "detail": job.detail }));
                return;
            }
            thread::sleep(super::POLL);
        }
    });

    let options = Options {
        scanner: || NotScanned,
        scan_patience: Duration::ZERO,
        network: Network::Public,
        vpn: VpnSources::this_pc(),
        trash: |_| Err(io::Error::other("tests never use the Recycle Bin")),
        // Silent in an install that MMAGNET_HOME moved.
        notifier: Notifier::this_pc(),
        awake: mmagnet::worker::Awake(std::sync::Arc::new(|| None)),
        idle_timeout: super::LIMIT,
        program: env::current_exe().expect("own program"),
    };
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(worker::run(config, options))
        .expect("worker");
}
