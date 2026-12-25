//! The real worker process, started the way a client starts it. It has no jobs, so it never goes
//! online.
#![cfg(windows)]

use std::fs;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mmagnet::config::Config;
use mmagnet::safety::allowlist::Allowlist;
use mmagnet::worker::ipc::{Client, Request, Response};
use mmagnet::worker::spawn;

/// Every worker the test starts, including one that lost the race and is about to exit. Stops them
/// even if the test fails.
#[derive(Default)]
struct Started(Mutex<Vec<u32>>);

impl Started {
    fn stop_all(&self) {
        let ids = std::mem::take(&mut *self.0.lock().expect("ids"));
        for id in ids {
            // Fails for one that has exited already.
            let _ = Command::new("taskkill")
                .args(["/F", "/PID", &id.to_string()])
                .output();
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[test]
fn a_client_starts_one_worker_and_can_start_another_after_a_crash() {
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
    let started = Started::default();
    let start = || {
        let id = spawn::detached(
            env!("CARGO_BIN_EXE_mmagnet").as_ref(),
            &[("MMAGNET_HOME", home.path().as_os_str())],
        )?;
        started.0.lock().expect("ids").push(id);
        Ok(())
    };
    let connect = || {
        let mut client = Client::connect_or_start(&config, start).expect("worker");
        let reply = client.request(&Request::List).expect("reply");
        assert_eq!(reply, Ok(Response::Jobs(vec![])));
        client.worker_pid().expect("pid").expect("known")
    };
    let first = std::thread::scope(|scope| {
        let clients = [scope.spawn(connect), scope.spawn(connect)];
        clients.map(|client| client.join().expect("client"))
    });
    assert_eq!(first[0], first[1]);
    assert_eq!(connect(), first[0]);

    started.stop_all();
    assert_ne!(connect(), first[0]);

    started.stop_all();
    // Windows releases a killed process's files a moment later.
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::remove_dir_all(home.path()).is_err() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!home.path().exists());
}

#[test]
fn a_worker_that_cannot_start_leaves_the_reason() {
    let home = tempfile::tempdir().expect("temp dir");
    let state = home.path().join("state");
    fs::create_dir(&state).expect("create dir");
    fs::write(state.join("jobs.json"), "damaged").expect("write");
    let output = Command::new(env!("CARGO_BIN_EXE_mmagnet"))
        .arg("worker")
        .env("MMAGNET_HOME", home.path())
        .output()
        .expect("run");
    assert!(!output.status.success());
    let log = fs::read_to_string(state.join("worker.log")).expect("log");
    assert!(log.contains("cannot read the queue"), "{log}");
}
