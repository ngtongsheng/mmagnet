//! The app's own program as the background worker, and the app's reads of its queue. The queue is empty,
//! so nothing goes online.
#![cfg(windows)]

use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use mmagnet::config::{Config, ConfigError};
use mmagnet::safety::allowlist::Allowlist;
use mmagnet::settings::running_worker;
use mmagnet::worker::spawn;
use mmagnet_app::queue_snapshot::{ReadError, read};

/// A folder with a config, a copy of the app's program that a test can replace, and the workers that
/// the test started. Stops them and removes the folder, also if the test fails.
struct Install {
    home: tempfile::TempDir,
    config: Config,
    program: PathBuf,
    workers: Mutex<Vec<u32>>,
}

impl Install {
    fn new() -> Self {
        let home = tempfile::tempdir().expect("temp dir");
        let config = Config {
            quarantine_dir: home.path().join("quarantine"),
            output_dir: home.path().join("output"),
            state_dir: home.path().join("state"),
            allowlist: Allowlist::default(),
            upload_limit_kbps: 100.try_into().expect("nonzero"),
            max_active: 2.try_into().expect("nonzero"),
            download_limit_kbps: None,
            keep_awake: true,
            vpn_adapter: None,
        };
        let program = home.path().join("mmagnet-app.exe");
        fs::copy(env!("CARGO_BIN_EXE_mmagnet-app"), &program).expect("copy the program");
        Self {
            home,
            config,
            program,
            workers: Mutex::default(),
        }
    }

    /// One read of the queue, as the page asks for it.
    fn read(&self, start: bool) -> Result<serde_json::Value, ReadError> {
        let snapshot = read(Ok(self.config.clone()), start, || {
            let home = [("MMAGNET_HOME", self.home.path().as_os_str())];
            let id = spawn::detached(&self.program, &home)?;
            self.workers.lock().expect("ids").push(id);
            Ok(())
        })?;
        Ok(serde_json::to_value(snapshot).expect("serialize"))
    }

    fn started(&self) -> Vec<u32> {
        self.workers.lock().expect("ids").clone()
    }

    fn stop_all(&self) {
        for id in self.started() {
            // Fails for one that has exited already.
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &id.to_string()])
                .output();
        }
    }
}

impl Drop for Install {
    fn drop(&mut self) {
        self.stop_all();
        // Windows releases a killed process's files a moment later.
        wait(|| fs::remove_dir_all(self.home.path()).is_ok());
    }
}

/// False if `done` did not come true in time.
fn wait(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Asked of Windows, not of the worker: a connection would be one more client.
fn runs(id: u32) -> bool {
    let list = Command::new("tasklist")
        .args(["/NH", "/FI", &format!("PID eq {id}")])
        .output()
        .expect("tasklist");
    String::from_utf8_lossy(&list.stdout).contains(&id.to_string())
}

#[test]
fn a_read_leaves_no_connection_open_so_a_replaced_worker_exits() {
    let install = Install::new();
    let queue = install.read(true).expect("queue");
    assert_eq!(queue["jobs"], serde_json::json!([]));
    let first = install.started()[0];

    // An update: the running program is moved aside and a newer one takes its name. A worker with a
    // client would stay.
    fs::rename(&install.program, install.home.path().join("old.exe")).expect("move aside");
    fs::copy(env!("CARGO_BIN_EXE_mmagnet-app"), &install.program).expect("new program");
    File::options()
        .write(true)
        .open(&install.program)
        .and_then(|file| file.set_modified(SystemTime::now()))
        .expect("date the new program");

    assert!(
        wait(|| !runs(first)),
        "the replaced worker is still running"
    );
    install.read(true).expect("queue from the new worker");
    assert_eq!(install.started().len(), 2);
}

#[test]
fn a_read_that_may_not_start_a_worker_starts_none_and_finds_one_that_is_back() {
    let install = Install::new();
    let gone = install.read(false);
    assert!(matches!(gone, Err(ReadError::Worker(_))), "{gone:?}");
    assert!(install.started().is_empty());
    assert!(running_worker(&install.config).expect("look").is_none());

    install.read(true).expect("started");
    install.read(false).expect("found");

    install.stop_all();
    assert!(wait(|| !runs(install.started()[0])));
    let gone = install.read(false);
    assert!(matches!(gone, Err(ReadError::Worker(_))), "{gone:?}");
    assert_eq!(install.started().len(), 1);
}

#[test]
fn a_worker_that_cannot_start_and_a_bad_config_are_different_errors() {
    let install = Install::new();
    let failed = read(Ok(install.config.clone()), true, || {
        Err(io::Error::other("no\nprogram"))
    });
    assert_eq!(
        failed.err(),
        Some(ReadError::Worker(
            "Cannot read the queue: no program".to_owned()
        ))
    );

    let bad = ConfigError::BadValue {
        key: "max_active",
        problem: "must be a number".to_owned(),
    };
    let failed = read(Err(bad), true, || panic!("must not start a worker"));
    assert!(matches!(failed, Err(ReadError::Other(_))));
}
