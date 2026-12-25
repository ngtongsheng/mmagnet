//! The app's own program as the background worker, and the link to it. The queue is empty, so nothing
//! goes online.
#![cfg(windows)]

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, thread};

use rsmagnet::config::Config;
use rsmagnet::safety::allowlist::Allowlist;
use rsmagnet::worker::ipc::{Client, Request, Response};
use rsmagnet::worker::spawn;
use rsmagnet_app::worker_link::WorkerLink;

/// The workers of the test. Stops them even if the test fails.
#[derive(Default)]
struct Started(Mutex<Vec<u32>>);

impl Started {
    fn count(&self) -> usize {
        self.0.lock().expect("ids").len()
    }

    fn stop_all(&self) {
        for id in self.0.lock().expect("ids").iter() {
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
fn the_link_keeps_its_connection_and_reconnects_after_the_worker_went_away() {
    let home = tempfile::tempdir().expect("temp dir");
    let config = Config {
        quarantine_dir: home.path().join("quarantine"),
        output_dir: home.path().join("output"),
        state_dir: home.path().join("state"),
        allowlist: Allowlist::default(),
        upload_limit_kbps: 100.try_into().expect("nonzero"),
        max_active: 2.try_into().expect("nonzero"),
        vpn_adapter: None,
    };
    let workers = Arc::new(Started::default());
    let connections = Arc::new(Mutex::new(0));
    let link = WorkerLink::new({
        let (workers, connections) = (workers.clone(), connections.clone());
        let home = home.path().to_owned();
        move || {
            *connections.lock().expect("count") += 1;
            Client::connect_or_start(&config, || {
                let id = spawn::detached(
                    env!("CARGO_BIN_EXE_rsmagnet-app").as_ref(),
                    &[("RSMAGNET_HOME", home.as_os_str())],
                )?;
                workers.0.lock().expect("ids").push(id);
                Ok(())
            })
        }
    });
    let list = || {
        let reply = link.request(&Request::List).expect("reply");
        assert_eq!(reply, Ok(Response::Jobs(vec![])));
    };

    list();
    list();
    assert_eq!(
        (workers.count(), *connections.lock().expect("count")),
        (1, 1)
    );

    workers.stop_all();
    list();
    assert_eq!(
        (workers.count(), *connections.lock().expect("count")),
        (2, 2)
    );

    workers.stop_all();
    // Windows releases a killed process's files a moment later.
    let deadline = Instant::now() + Duration::from_secs(10);
    while fs::remove_dir_all(home.path()).is_err() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    assert!(!home.path().exists());
}
