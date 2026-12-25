//! The real binary: exit codes, `--json` output and the worker it starts. Nothing here reaches the
//! network: every torrent is refused or rejected before BitTorrent starts.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use mmagnet::worker::ipc::MAX_TORRENT_BYTES;
use serde_json::{Value, json};

/// A separate install in a temp folder. Stops its worker when dropped, also if the test fails.
struct Home(tempfile::TempDir);

struct Ran {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("temp dir"))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mmagnet"));
        command.args(args).env("MMAGNET_HOME", self.0.path());
        command
    }

    fn run(&self, args: &[&str]) -> Ran {
        ran(self.command(args))
    }

    /// The exit code and the one JSON document.
    fn json(&self, args: &[&str]) -> (i32, Value) {
        let ran = self.run(&[args, &["--json"]].concat());
        (ran.code, document(&ran))
    }

    /// The exit code and the error's `code`.
    fn error(&self, args: &[&str]) -> (i32, String) {
        let (code, document) = self.json(args);
        error_of(code, &document)
    }

    fn file(&self, name: &str, content: &[u8]) -> String {
        let path: PathBuf = self.0.path().join(name);
        fs::write(&path, content).expect("write");
        path.to_str().expect("unicode path").to_owned()
    }
}

fn ran(mut command: Command) -> Ran {
    let output = command.output().expect("run");
    Ran {
        code: output.status.code().expect("exit code"),
        stdout: String::from_utf8(output.stdout).expect("utf-8"),
        stderr: String::from_utf8(output.stderr).expect("utf-8"),
    }
}

/// Parsing fails if anything precedes or follows the document.
fn document(ran: &Ran) -> Value {
    assert_eq!(ran.stderr, "");
    serde_json::from_str(&ran.stdout).unwrap_or_else(|e| panic!("{e}: {:?}", ran.stdout))
}

fn error_of(code: i32, document: &Value) -> (i32, String) {
    let error = &document["error"];
    assert!(error["message"].is_string(), "{document}");
    (code, error["code"].as_str().expect("code").to_owned())
}

#[test]
fn usage_errors_are_exit_2_without_a_worker() {
    let home = Home::new();
    let large = home.file("large.torrent", &vec![b'd'; MAX_TORRENT_BYTES + 1]);
    let missing = home.0.path().join("missing.torrent");
    let missing = missing.to_str().expect("unicode path");
    let cases: [&[&str]; 11] = [
        &["frobnicate"],
        &["cancel"],
        &["autostart"],
        &["release", "1", "0"],
        &["add", "magnet:?x", "--files", "one"],
        &["add", "magnet:?x", "--allow-all"],
        &["add", "magnet:?x", "--sha256", "ab"],
        &["add", "https://example.org/a.srt", "--files", "0"],
        &["add", "https://example.org/a.srt", "--sha256", "ab"],
        &["ls", missing],
        &["add", &large],
    ];
    for args in cases {
        assert_eq!(home.error(args), (2, "usage".to_owned()), "{args:?}");
        let human = home.run(args);
        assert_eq!((human.code, human.stdout.as_str()), (2, ""), "{args:?}");
        assert!(!human.stderr.is_empty(), "{args:?}");
    }
    assert!(!home.0.path().join("state").exists());
}

#[test]
fn an_http_link_is_exit_4_without_a_worker_and_is_not_quoted() {
    let home = Home::new();
    for link in [
        "http://example.org/a.srt?key=secret",
        "https://example.org/a b?key=secret",
    ] {
        let (code, refused) = home.json(&["ls", link]);
        assert!(!refused.to_string().contains("secret"), "{refused}");
        assert_eq!(error_of(code, &refused), (4, "refused".to_owned()));
    }
    assert!(!home.0.path().join("state").exists());
}

#[test]
fn help_and_version_succeed_and_fit_in_json() {
    let home = Home::new();
    let (code, help) = home.json(&["--help"]);
    assert_eq!(code, 0);
    let help = help["help"].as_str().expect("help");
    assert!(
        help.contains("status") && !help.contains("worker"),
        "{help}"
    );
    let (code, version) = home.json(&["--version"]);
    let expected = json!({ "version": concat!("mmagnet ", env!("CARGO_PKG_VERSION")) });
    assert_eq!((code, version), (0, expected));
}

/// Only the help: the command itself reads and writes the user's real registrations.
#[test]
fn links_is_a_windows_command() {
    let home = Home::new();
    if cfg!(windows) {
        let (code, help) = home.json(&["links", "--help"]);
        assert_eq!(code, 0, "{help}");
        let help = help["help"].as_str().expect("help");
        for action in ["enable", "disable", "status"] {
            assert!(help.contains(action), "{help}");
        }
    } else {
        assert_eq!(home.error(&["links", "status"]), (2, "usage".to_owned()));
    }
}

#[test]
fn the_tui_is_exit_4_without_a_terminal() {
    let home = Home::new();
    // The output is captured, so this is how a script or an agent would run it.
    for args in [&[][..], &["tui"]] {
        assert_eq!(home.error(args), (4, "refused".to_owned()), "{args:?}");
        let human = home.run(args);
        assert_eq!((human.code, human.stdout.as_str()), (4, ""), "{args:?}");
        assert!(human.stderr.contains("terminal"), "{}", human.stderr);
    }
    assert!(!home.0.path().join("state").exists());
}

#[test]
fn open_is_exit_4_without_a_terminal_and_hidden_from_help() {
    let home = Home::new();
    let torrent = home.file("t.torrent", b"d");
    for target in [
        &["magnet:?xt=urn:btih:aa"][..],
        &[&torrent],
        &["magnet:?x", "--json", ""],
        &[],
    ] {
        // `--json` before `--`, where the link cannot put it.
        let args = [&["open", "--json", "--"], target].concat();
        let ran = home.run(&args);
        assert_eq!(
            error_of(ran.code, &document(&ran)),
            (4, "refused".to_owned()),
            "{args:?}"
        );
    }
    assert!(!home.0.path().join("state").exists());
    let help = home.run(&["--help"]).stdout;
    assert!(
        !help
            .lines()
            .any(|line| line.trim_start().starts_with("open ")),
        "{help}"
    );
}

#[test]
fn settings_are_shown_and_changed_without_a_worker() {
    let home = Home::new();
    let path = home.0.path().join("config.toml");
    let json = |upload: u32, active: u32| json!({ "upload_limit_kbps": upload, "max_active": active, "download_limit_kbps": null, "keep_awake": true, "vpn_adapter": null, "file": path });
    let text = |upload: u32, active: u32| {
        format!(
            "upload_limit_kbps: {upload} KiB/s\nmax_active: {active}\ndownload_limit_kbps: none\n\
             keep_awake: on\nfile: {}\n",
            path.display()
        )
    };
    assert_eq!(home.json(&["config"]), (0, json(100, 2)));
    assert_eq!(home.run(&["config"]).stdout, text(100, 2));
    assert!(!path.exists());

    let set = home.run(&["config", "set", "upload_limit_kbps", "250"]);
    assert_eq!((set.code, set.stdout), (0, text(250, 2)));
    let set = home.json(&["config", "set", "max_active", "4"]);
    assert_eq!(set, (0, json(250, 4)));
    assert_eq!(home.json(&["config"]), (0, json(250, 4)));
    assert_eq!(home.run(&["config"]).stdout, text(250, 4));

    let (code, set) = home.json(&["config", "set", "download_limit_kbps", "500"]);
    assert_eq!((code, &set["download_limit_kbps"]), (0, &json!(500)));
    let (code, set) = home.json(&["config", "set", "keep_awake", "off"]);
    assert_eq!((code, &set["keep_awake"]), (0, &json!(false)));
    let (code, set) = home.json(&["config", "set", "download_limit_kbps", "none"]);
    assert_eq!((code, &set["download_limit_kbps"]), (0, &json!(null)));
    assert!(!home.0.path().join("state").exists());
}

const LOCKED_BY_HAND: &str = "# mine\nmax_active = 3 # three\n# the lock\n\
                              vpn_adapter = 'mmagnet test adapter'\n# end\n";

#[test]
fn a_lock_is_shown_and_removed_without_a_worker() {
    let home = Home::new();
    let path = home.0.path().join("config.toml");
    fs::write(&path, LOCKED_BY_HAND).expect("write");
    let locked = json!({ "vpn_adapter": "mmagnet test adapter", "state": null, "note": null });
    assert_eq!(home.json(&["vpn"]), (0, locked));
    assert_eq!(
        home.json(&["config"]).1["vpn_adapter"],
        "mmagnet test adapter"
    );

    let (code, unlocked) = home.json(&["vpn", "unlock"]);
    assert_eq!(code, 0, "{unlocked}");
    assert_eq!(unlocked["vpn_adapter"], Value::Null);
    let note = unlocked["note"].as_str().expect("note");
    assert!(note.contains("normal connection"), "{note}");
    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "# mine\nmax_active = 3 # three\n# the lock\n# end\n"
    );
    assert_eq!(
        home.run(&["vpn"]).stdout,
        "VPN lock: off\nstate: no worker runs; the next one starts with this setting\n"
    );
    assert!(!home.0.path().join("state").exists());
}

/// The names of this PC's adapters, as `vpn list` gives them.
#[cfg(windows)]
fn adapters(home: &Home) -> Vec<String> {
    let (code, listed) = home.json(&["vpn", "list"]);
    assert_eq!(code, 0, "{listed}");
    let adapters = listed["adapters"].as_array().expect("adapters");
    adapters
        .iter()
        .map(|adapter| {
            assert!(adapter["connected"].is_boolean(), "{listed}");
            adapter["name"].as_str().expect("name").to_owned()
        })
        .collect()
}

#[cfg(windows)]
#[test]
fn a_listed_adapter_can_be_locked_and_unlocked_without_a_worker() {
    let home = Home::new();
    let path = home.0.path().join("config.toml");
    let before = "# mine\nmax_active = 3 # three\n# end\n";
    fs::write(&path, before).expect("write");
    let names = adapters(&home);
    assert!(!names.iter().any(|name| name.starts_with("Loopback")));
    let name = names.first().expect("a network adapter");

    let (code, locked) = home.json(&["vpn", "lock", name]);
    assert_eq!(code, 0, "{locked}");
    assert_eq!(locked["vpn_adapter"], name.as_str());
    assert_eq!(locked["state"], Value::Null);
    let after = fs::read_to_string(&path).expect("read");
    let added = after
        .strip_prefix(before)
        .expect("comments and layout kept");
    assert!(added.starts_with("vpn_adapter = "), "{added}");
    assert_eq!(home.json(&["config"]).1["vpn_adapter"], name.as_str());

    assert_eq!(home.json(&["vpn", "unlock"]).0, 0);
    assert_eq!(fs::read_to_string(&path).expect("read"), before);
    assert!(!home.0.path().join("state").exists());
}

#[cfg(windows)]
#[test]
fn an_unknown_adapter_is_exit_2_and_names_those_there_are() {
    let home = Home::new();
    let names = adapters(&home);
    let (code, refused) = home.json(&["vpn", "lock", "mmagnet test adapter"]);
    let message = refused["error"]["message"].as_str().expect("message");
    assert_eq!(error_of(code, &refused), (2, "usage".to_owned()));
    assert!(message.contains("Connect the VPN first"), "{message}");
    for name in names {
        assert!(message.contains(&name), "{name}: {message}");
    }
    assert!(!home.0.path().join("config.toml").exists());
}

#[test]
fn a_setting_that_is_not_accepted_is_exit_2_and_writes_nothing() {
    let home = Home::new();
    let cases = [
        ["upload_limit_kbps", "15"],
        ["max_active", "0"],
        ["output_dir", "x"],
        ["max_active", "abc"],
        ["download_limit_kbps", "15"],
        ["download_limit_kbps", "0"],
        ["keep_awake", "yes"],
    ];
    for [key, value] in cases {
        let args = ["config", "set", key, value];
        assert_eq!(home.error(&args), (2, "usage".to_owned()), "{args:?}");
        assert!(!home.0.path().join("config.toml").exists(), "{args:?}");
    }
}

#[test]
fn an_invalid_settings_file_is_exit_1_and_stays_as_it_is() {
    let home = Home::new();
    let path = home.file("config.toml", b"alowlist = []");
    for args in [&["config"][..], &["config", "set", "max_active", "4"]] {
        assert_eq!(home.error(args), (1, "failed".to_owned()), "{args:?}");
    }
    assert_eq!(fs::read(path).expect("read"), b"alowlist = []");
}

#[test]
fn other_failures_are_exit_1() {
    let home = Home::new();
    home.file("config.toml", b"alowlist = []");
    let (code, document) = home.json(&["status"]);
    let message = document["error"]["message"].to_string();
    assert!(message.contains("alowlist"), "{message}");
    assert_eq!(error_of(code, &document), (1, "failed".to_owned()));
}

#[test]
fn a_worker_that_cannot_be_started_is_exit_5() {
    let home = Home::new();
    // Windows finds PowerShell, which starts the worker, through this. Other systems have no
    // worker yet.
    let mut command = home.command(&["status", "--json"]);
    command.env_remove("SystemRoot");
    let ran = ran(command);
    assert_eq!(
        error_of(ran.code, &document(&ran)),
        (5, "worker-unavailable".to_owned())
    );
}

#[cfg(windows)]
mod with_a_worker {
    use std::time::{Duration, Instant};

    use mmagnet::config::Config;
    use mmagnet::safety::allowlist::Allowlist;
    use mmagnet::worker::ipc::{Client, Request, Response};

    use super::*;

    impl Home {
        fn worker(&self) -> std::io::Result<Client> {
            let home = self.0.path();
            Client::connect(&Config {
                quarantine_dir: home.join("quarantine"),
                output_dir: home.join("output"),
                state_dir: home.join("state"),
                allowlist: Allowlist::default(),
                upload_limit_kbps: 100.try_into().expect("nonzero"),
                max_active: 2.try_into().expect("nonzero"),
                download_limit_kbps: None,
                keep_awake: true,
                vpn_adapter: None,
            })
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let Ok(client) = self.worker() else {
                return;
            };
            let id = client.worker_pid().expect("pid").expect("known");
            drop(client);
            Command::new("taskkill")
                .args(["/F", "/PID", &id.to_string()])
                .output()
                .expect("taskkill");
            // Windows releases a killed process's files a moment later.
            let deadline = Instant::now() + Duration::from_secs(10);
            while fs::remove_dir_all(self.0.path()).is_err() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    /// What another install leaves in the quarantine for a sweep to check.
    fn hand_over(home: &Home, id: &str, file: &str, content: &str, size: usize) {
        let folder = home.0.path().join("quarantine").join(id);
        fs::create_dir_all(folder.join("files")).expect("create dir");
        fs::write(folder.join("files").join(file), content).expect("write");
        let manifest = json!({
            "version": 1,
            "job_id": id,
            "torrent_name": "Show",
            "info_hash": "0123456789abcdef0123456789abcdef01234567",
            "files": [{ "path": [file], "size": size }],
        });
        fs::write(folder.join("handoff.json"), manifest.to_string()).expect("write");
    }

    /// A .torrent file of one-byte files.
    fn torrent(name: &str, files: &[&str]) -> Vec<u8> {
        let files: Vec<_> = files.iter().map(|&file| (file, 1)).collect();
        sized_torrent(name, &files)
    }

    /// A .torrent file of files of these lengths, all in one piece.
    fn sized_torrent(name: &str, files: &[(&str, u32)]) -> Vec<u8> {
        let mut text = "d4:infod5:filesl".to_owned();
        for (file, length) in files {
            text += &format!("d6:lengthi{length}e4:pathl{}:{file}ee", file.len());
        }
        text += &format!("e4:name{}:{name}", name.len());
        text += "12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        text.into_bytes()
    }

    /// The lock names an adapter that is not there, so the job stays in line and nothing goes out.
    #[test]
    fn likely_junk_is_named_by_ls_and_still_taken_by_add() {
        let home = Home::new();
        home.file("config.toml", b"vpn_adapter = 'mmagnet test adapter'");
        let files = [("Film.mkv", 2), ("sample.mkv", 1)];
        let source = home.file("t.torrent", &sized_torrent("Film", &files));

        let (code, listed) = home.json(&["ls", &source]);
        assert_eq!(code, 0, "{listed}");
        assert_eq!(listed["files"][0]["junk"], Value::Null);
        assert_eq!(listed["files"][1]["junk"], "sample");
        assert_eq!(
            home.run(&["ls", &source]).stdout,
            "Film\n   0         2 B  Film.mkv\n   1         1 B  sample.mkv  [likely junk, sample]\n"
        );

        let (code, added) = home.json(&["add", &source]);
        assert_eq!(code, 0, "{added}");
        let id = added["id"].as_str().expect("id").to_owned();
        let reply = home
            .worker()
            .expect("worker")
            .request(&Request::Files { id })
            .expect("reply");
        let Ok(Response::Files { picked, .. }) = reply else {
            panic!("no file list: {reply:?}");
        };
        assert_eq!(picked, [0, 1]);
    }

    #[test]
    fn captured_output_returns_while_the_worker_keeps_running() {
        let home = Home::new();
        let started = Instant::now();
        let (code, jobs) = home.json(&["status"]);
        // An idle worker lives for a minute; output that waited for it would take that long.
        assert!(started.elapsed() < Duration::from_secs(30));
        assert_eq!((code, jobs), (0, json!({ "jobs": [] })));
        assert!(home.worker().is_ok());
        assert_eq!(home.run(&["status"]).stdout, "no jobs\n");
    }

    /// The lock names an adapter that is not there, so the job stays in line and nothing goes out.
    #[test]
    fn a_download_is_paused_and_resumed() {
        let home = Home::new();
        fs::write(home.0.path().join("config.toml"), LOCKED_BY_HAND).expect("write");
        let source = home.file("t.torrent", &torrent("Docs", &["notes.txt"]));
        let (code, added) = home.json(&["add", &source]);
        assert_eq!(code, 0, "{added}");
        let id = added["id"].as_str().expect("id");
        let job = || home.json(&["status", id]).1["jobs"][0].clone();

        assert_eq!(home.json(&["pause", id]), (0, json!({ "paused": id })));
        let paused = job();
        assert_eq!(paused["job"]["state"], "queued", "{paused}");
        assert_eq!(paused["job"]["paused"], "user", "{paused}");
        assert_eq!(paused["waiting"], "paused until you resume it", "{paused}");
        let human = home.run(&["status", id]).stdout;
        assert!(
            human.starts_with(&format!("{id}  paused  Docs\n")),
            "{human}"
        );

        assert_eq!(home.json(&["resume", id]), (0, json!({ "resumed": id })));
        let resumed = job();
        assert_eq!(resumed["job"]["paused"], Value::Null, "{resumed}");
        assert_ne!(resumed["waiting"], paused["waiting"], "{resumed}");
        let human = home.run(&["pause", id]);
        assert_eq!(
            (human.code, human.stdout),
            (0, format!("paused job {id}\n"))
        );
        let human = home.run(&["resume", id]);
        assert_eq!(
            (human.code, human.stdout),
            (0, format!("resumed job {id}\n"))
        );

        assert_eq!(home.json(&["cancel", id]).0, 0);
        for command in ["pause", "resume"] {
            assert_eq!(home.error(&[command, id]), (1, "failed".to_owned()));
            assert_eq!(
                home.error(&[command, "no-such-job"]),
                (3, "no-such-job".to_owned())
            );
        }
    }

    #[test]
    fn a_running_worker_takes_a_changed_setting() {
        let home = Home::new();
        assert_eq!(home.run(&["status"]).code, 0);
        // A worker that did not take it would make this exit 5.
        let (code, settings) = home.json(&["config", "set", "max_active", "3"]);
        assert_eq!(
            (code, &settings["max_active"]),
            (0, &json!(3)),
            "{settings}"
        );
        assert!(home.worker().is_ok());
    }

    /// The lock names no adapter of this PC, so the worker starts held and stays off the network.
    #[test]
    fn a_running_worker_shows_its_lock_and_takes_the_unlock() {
        let home = Home::new();
        let path = home.0.path().join("config.toml");
        fs::write(&path, LOCKED_BY_HAND).expect("write");
        assert_eq!(home.run(&["status"]).code, 0);

        let (code, shown) = home.json(&["vpn"]);
        assert_eq!(code, 0, "{shown}");
        assert_eq!(shown["vpn_adapter"], "mmagnet test adapter");
        assert!(shown["state"]["held"]["reason"].is_string(), "{shown}");
        assert_eq!(shown["note"], Value::Null);

        // A change by hand does not reach the worker.
        fs::write(&path, "").expect("write");
        let (code, shown) = home.json(&["vpn"]);
        assert_eq!(
            (code, &shown["vpn_adapter"]),
            (0, &json!("mmagnet test adapter"))
        );
        let note = shown["note"].as_str().expect("note");
        assert!(note.contains("config.toml says no lock"), "{note}");

        let (code, unlocked) = home.json(&["vpn", "unlock"]);
        assert_eq!(
            (code, &unlocked["state"]),
            (0, &json!("open")),
            "{unlocked}"
        );
        assert_eq!(home.json(&["vpn"]).1["vpn_adapter"], Value::Null);
    }

    #[test]
    fn a_piece_length_of_zero_is_exit_4_and_ends_as_a_rejected_job() {
        let home = Home::new();
        let torrent = "d4:infod5:filesld6:lengthi5e4:pathl5:a.mkveee4:name4:test\
                       12:piece lengthi0e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";
        let source = home.file("t.torrent", torrent.as_bytes());
        let (code, refused) = home.json(&["ls", &source]);
        assert_eq!(error_of(code, &refused), (4, "refused".to_owned()));
        let message = refused["error"]["message"].as_str().expect("message");
        assert!(message.contains("piece length"), "{message}");

        assert_eq!(home.json(&["add", &source]).0, 0);
        let deadline = Instant::now() + Duration::from_secs(10);
        let job = loop {
            let job = home.json(&["status"]).1["jobs"][0]["job"].clone();
            if job["state"] == "rejected" || Instant::now() > deadline {
                break job;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(job["state"], "rejected", "{job}");
    }

    #[test]
    fn a_job_is_added_shown_and_cleaned_away() {
        let home = Home::new();
        // Nothing in it is allowlisted, so the job ends without going online.
        let source = home.file("t.torrent", &torrent("Docs", &["notes.txt"]));
        let (code, added) = home.json(&["add", &source]);
        assert_eq!(code, 0, "{added}");
        let id = added["id"].as_str().expect("id");

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let (code, status) = home.json(&["status", id]);
            assert_eq!(code, 0, "{status}");
            if status["jobs"][0]["job"]["state"] == "rejected" {
                break;
            }
            assert!(Instant::now() < deadline, "{status}");
            std::thread::sleep(Duration::from_millis(50));
        }
        let line = home.run(&["status"]).stdout;
        assert!(
            line.starts_with(&format!("{id}  rejected  Docs\n")),
            "{line}"
        );

        assert_eq!(home.error(&["cancel", id]), (1, "failed".to_owned()));
        assert_eq!(home.json(&["clean"]), (0, json!({ "cleaned": [id] })));
        for command in ["status", "cancel"] {
            assert_eq!(home.error(&[command, id]), (3, "no-such-job".to_owned()));
        }
    }

    #[test]
    fn a_sweep_waits_for_the_gate_and_reports_each_job() {
        let home = Home::new();
        assert_eq!(home.run(&["sweep"]).stdout, "nothing to sweep\n");
        let subtitles = "1\n00:00:01,000 --> 00:00:04,000\nHello there.\n\n\
                         2\n00:00:05,000 --> 00:00:08,000\nGeneral greeting.\n";
        for (id, size) in [("0a1b2c3d", subtitles.len()), ("ffffffff", 1)] {
            hand_over(&home, id, "a.srt", subtitles, size);
        }
        // The real Defender scans the first one.
        let (code, swept) = home.json(&["sweep"]);
        assert_eq!(code, 0, "{swept}");
        assert_eq!(swept["problems"], json!([]));
        let mut states: Vec<_> = swept["jobs"]
            .as_array()
            .expect("jobs")
            .iter()
            .map(|status| {
                (
                    status["job"]["id"].as_str(),
                    status["job"]["state"].as_str(),
                )
            })
            .collect();
        states.sort();
        let expected = [("0a1b2c3d", "done"), ("ffffffff", "rejected")];
        assert_eq!(states, expected.map(|(id, state)| (Some(id), Some(state))));
        let moved = home.0.path().join("output").join("Show").join("a.srt");
        assert_eq!(fs::read_to_string(moved).expect("read"), subtitles);
    }

    #[test]
    fn delete_removes_a_held_job_and_its_quarantine() {
        let home = Home::new();
        assert_eq!(
            home.error(&["delete", "nope"]),
            (3, "no-such-job".to_owned())
        );
        // Not on the allowlist, so both are held without a scan.
        let ids = ["0a1b2c3d", "ffffffff"];
        for id in ids {
            hand_over(&home, id, "setup.exe", "MZ", 2);
        }
        let (code, swept) = home.json(&["sweep"]);
        assert_eq!(code, 0, "{swept}");
        for job in swept["jobs"].as_array().expect("jobs") {
            assert_eq!(job["job"]["state"], "held", "{swept}");
        }
        let folder = |id| home.0.path().join("quarantine").join(id);
        assert!(folder(ids[0]).join("files").join("setup.exe").exists());

        // Nothing was delivered, so `--downloads` has nothing to hand to the Recycle Bin.
        assert_eq!(
            home.json(&["delete", ids[0], "--downloads"]),
            (
                0,
                json!({ "deleted": ids[0], "trashed": [], "problems": [] })
            )
        );
        let human = home.run(&["delete", ids[1]]);
        assert_eq!(
            (human.code, human.stdout),
            (0, format!("deleted job {}\n", ids[1]))
        );

        for id in ids {
            assert!(!folder(id).exists());
        }
        assert_eq!(home.json(&["status"]), (0, json!({ "jobs": [] })));
    }

    #[test]
    fn delete_of_one_held_file_takes_the_job_with_its_last_one() {
        let home = Home::new();
        let id = "0a1b2c3d";
        hand_over(&home, id, "setup.exe", "MZ", 2);
        assert_eq!(home.json(&["sweep"]).0, 0);

        assert_eq!(
            home.error(&["delete", id, "--file", "1"]),
            (4, "refused".to_owned())
        );
        assert_eq!(
            home.json(&["delete", id, "--file", "0"]),
            (0, json!({ "deleted": id, "file": 0 }))
        );
        assert!(!home.0.path().join("quarantine").join(id).exists());
        assert_eq!(home.json(&["status"]), (0, json!({ "jobs": [] })));
    }

    /// The file is replaced before each delete, so it never reaches the real Recycle Bin.
    #[test]
    fn delete_looks_at_the_torrent_file_only_when_asked() {
        let home = Home::new();
        for (flags, reported) in [(&[][..], 0), (&["--torrent"], 1)] {
            let source = home.file("t.torrent", &torrent("Docs", &["notes.txt"]));
            // A relative path: the worker has to get an absolute one.
            let mut add = home.command(&["add", "t.torrent", "--json"]);
            add.current_dir(home.0.path());
            let added = document(&ran(add));
            let id = added["id"].as_str().expect("id");
            fs::write(&source, "replaced").expect("write");

            let (code, deleted) = home.json(&[&["delete", id], flags].concat());
            assert_eq!((code, &deleted["trashed"]), (0, &json!([])), "{deleted}");
            let problems = deleted["problems"].as_array().expect("problems");
            assert_eq!(problems.len(), reported, "{deleted}");
            for problem in problems {
                let problem = problem.as_str().expect("text");
                assert!(
                    problem.contains("t.torrent") && problem.contains("content has changed"),
                    "{problem}"
                );
            }
            assert!(fs::exists(&source).expect("exists"));
        }
    }

    #[test]
    fn the_command_line_cannot_get_past_a_safety_rule() {
        let home = Home::new();
        let name = "Sh\u{200B}ow\u{2028}";
        let source = home.file("t.torrent", &torrent(name, &["a.srt", "setup.exe"]));
        let (code, listed) = home.json(&["ls", &source]);
        assert_eq!(code, 0, "{listed}");
        assert_eq!(listed["name"], name);
        assert_eq!(listed["files"][0]["allowlisted"], true);
        assert_eq!(listed["files"][1]["allowlisted"], false);
        assert_eq!(
            home.run(&["ls", &source]).stdout,
            "Show\n   0         1 B  a.srt\n   \
             1         1 B  setup.exe  [not on the allowlist, TUI or Magnet only]\n"
        );

        let (code, refused) = home.json(&["add", &source, "--files", "0,1"]);
        let message = refused["error"]["message"].to_string();
        assert!(message.contains("TUI"), "{message}");
        assert_eq!(error_of(code, &refused), (4, "refused".to_owned()));
        assert_eq!(
            home.error(&["add", &source, "--files", "2"]),
            (2, "usage".to_owned())
        );
        let unsafe_source = home.file("u.torrent", &torrent("Bad", &["a|b.srt"]));
        assert_eq!(
            home.error(&["ls", &unsafe_source]),
            (4, "refused".to_owned())
        );
        assert_eq!(home.error(&["add", "magnet:?x"]), (2, "usage".to_owned()));
        // None of the refused requests left a job behind.
        assert_eq!(home.json(&["status"]), (0, json!({ "jobs": [] })));
    }
}
