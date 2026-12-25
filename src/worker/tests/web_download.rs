//! Web downloads: one file from a link, against servers on this machine.

use std::io::{Read as _, Write as _};
use std::sync::mpsc::{Receiver, channel};

use aws_lc_rs::digest::{SHA256, digest};

use super::addresses::{ONLY_SECOND, SILENCE, redirect_to, tcp_server};
use super::vpn::{Pc, Relay, VPN};
use super::*;
use crate::worker::torrent_link::Rules;
use queue::PauseReason;

/// The public rules, but the servers of this machine speak plain http.
fn local() -> Rules {
    Rules {
        address: |ip| ip.is_loopback(),
        https_only: false,
        patience: Duration::from_secs(20),
    }
}

/// An answer that claims this size, whatever the body has.
fn claiming(size: usize, headers: &str, body: &[u8]) -> Vec<u8> {
    let head =
        format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n{headers}\r\n");
    [head.as_bytes(), body].concat()
}

fn answer(body: &str) -> Vec<u8> {
    claiming(body.len(), "", body.as_bytes())
}

fn serving(reply: Vec<u8>) -> (SocketAddr, Receiver<()>) {
    tcp_server(Ipv4Addr::LOCALHOST, Some(reply))
}

fn link(server: SocketAddr, path: &str) -> String {
    format!("http://{server}/{path}?key=secret")
}

/// A file that comes slowly, through a relay that counts.
async fn slow_file(pause: Duration) -> (Arc<Relay>, String, u64) {
    let content = subtitles("slow").repeat(20_000);
    let (server, _visits) = serving(answer(&content));
    let (relay, address) = Relay::to(server, pause).await;
    (relay, link(address, "slow.srt"), content.len() as u64)
}

impl Home {
    async fn start_web(
        &self,
        scanner: fn() -> FakeScanner,
        rules: Rules,
        network: Network,
        vpn: VpnSources,
    ) -> Arc<Worker<FakeScanner>> {
        let mut opened = self.open_with(scanner, network, vpn).await;
        Arc::get_mut(&mut opened.0).expect("not shared yet").links = rules;
        Self::serve(opened)
    }

    async fn start_local(&self) -> Arc<Worker<FakeScanner>> {
        let network = Network::Peers(vec![]);
        self.start_web(NO_THREAT, local(), network, no_vpn_lock())
            .await
    }

    async fn look(&self, url: &str) -> Result<ipc::WebPreview, Failure> {
        let url = url.to_owned();
        match self.ask(Request::PreviewWeb { url }).await? {
            Response::WebPreview(found) => Ok(found),
            other => panic!("no preview: {other:?}"),
        }
    }

    async fn try_web(&self, url: &str, name: &str, size: u64, sha256: Option<&str>) -> Reply {
        self.ask(Request::AddWeb {
            url: url.to_owned(),
            name: name.to_owned(),
            size,
            sha256: sha256.map(str::to_owned),
        })
        .await
    }

    async fn add_web(&self, url: &str, name: &str, size: u64, sha256: Option<&str>) -> String {
        match self.try_web(url, name, size, sha256).await {
            Ok(Response::Added { id }) => id,
            other => panic!("not added: {other:?}"),
        }
    }

    /// Why the job failed. The link's query is in nothing that a client gets.
    async fn fails(&self, id: &str) -> String {
        let job = self.wait_for(id, JobState::is_final).await;
        assert_eq!(job.state, JobState::Failed, "{job:?}");
        self.assert_no_secret().await;
        job.detail.expect("a reason")
    }

    async fn assert_no_secret(&self) {
        let list = format!("{:?}", self.ask(Request::List).await);
        assert!(!list.contains("secret") && !list.contains("http"), "{list}");
    }

    async fn gone(&self, relay: &Relay) {
        while relay.open() > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_good_file_leaves_through_the_gate_and_needs_no_session() {
    bounded(async {
        let home = Home::new();
        let content = subtitles("web");
        let (server, _visits) = serving(answer(&content));
        let worker = home.start_local().await;
        let url = link(server, "dir/My%20Show.srt");
        let found = home.look(&url).await.expect("found");
        let size = content.len() as u64;
        assert_eq!(
            (&*found.name, found.size, found.allowlisted),
            ("My Show.srt", size, true)
        );
        assert!(home.jobs().await.is_empty());

        let id = home.add_web(&url, &found.name, found.size, None).await;
        home.completes(&id).await;
        home.assert_no_secret().await;
        assert_eq!(worker.torrents.uploads(), None, "BitTorrent was started");
        #[cfg(windows)]
        {
            let delivered = home.config.output_dir.join("My Show.srt/My Show.srt");
            assert_eq!(fs::read_to_string(delivered).expect("read"), content);
        }
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_does_not_pass_the_gate_is_held() {
    use crate::gate::HeldReason;

    bounded(async {
        for (name, scanner, reason) in [
            ("a.exe", NO_THREAT, HeldReason::NotAllowlisted),
            ("a.mkv", NO_THREAT, HeldReason::TypeMismatch),
            ("a.srt", THREAT, HeldReason::Threat),
        ] {
            let home = Home::new();
            let content = subtitles("held");
            let (server, _visits) = serving(answer(&content));
            let network = Network::Peers(vec![]);
            home.start_web(scanner, local(), network, no_vpn_lock())
                .await;
            let url = link(server, name);
            let found = home.look(&url).await.expect("found");
            assert_eq!(found.allowlisted, name != "a.exe");
            let id = home.add_web(&url, name, found.size, None).await;
            let job = home.wait_for(&id, JobState::is_final).await;
            assert_eq!(job.state, JobState::Held);
            assert!(
                matches!(&job.files[0].state, FileState::Held { reason: r, .. } if *r == reason),
                "{job:?}"
            );
            assert!(!home.config.output_dir.join(name).join(name).exists());
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_hash_ends_the_job_before_the_gate() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_local().await;
        let (server, _visits) = serving(answer("abc"));
        let url = link(server, "a.srt");
        let wrong = "0".repeat(64);
        let id = home.add_web(&url, "a.srt", 3, Some(&wrong)).await;
        let problem = home.fails(&id).await;
        let actual = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(
            problem.contains(actual) && problem.contains(&wrong),
            "{problem}"
        );
        assert!(home.files_dir(&id).join("a.srt").exists());
        let release = Request::Release { id, file: 0 };
        assert!(home.ask(release).await.is_err());
        assert!(!home.config.output_dir.exists());

        let typed = format!("SHA256: {}", actual.to_uppercase());
        let id = home.add_web(&url, "a.srt", 3, Some(&typed)).await;
        // Whatever the gate says about three letters, they reached it.
        home.wait_for(&id, |state| {
            matches!(state, JobState::Done | JobState::Held)
        })
        .await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_name_gives_way_to_the_next_one() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_local().await;
        for (disposition, path, expected) in [
            ("filename=\"server.srt\"", "a.srt", Some("server.srt")),
            ("filename=\"../../up.srt\"", "a.srt", Some("up.srt")),
            ("filename=\"C:\\dir\\up.srt\"", "a.srt", Some("up.srt")),
            ("filename=\"..\"", "a.srt", Some("a.srt")),
            ("filename=\"a:b.srt\"", "a.srt", Some("a.srt")),
            ("filename=\"CON.srt\"", "a.srt", Some("a.srt")),
            ("filename*=UTF-8''a%0Ab.srt", "a.srt", Some("a.srt")),
            ("filename*=UTF-8''a%E2%80%AEb.srt", "a.srt", Some("a.srt")),
            ("filename=\"NUL\"", "dir/", None),
            ("filename=\"NUL\"", "x%5C..", None),
            ("filename=\"NUL\"", "%2e%2e%2fup.srt", Some("up.srt")),
        ] {
            let header = format!("Content-Disposition: attachment; {disposition}\r\n");
            let (server, _visits) = serving(claiming(1, &header, b"x"));
            let found = home.look(&link(server, path)).await;
            let name = found.as_ref().ok().map(|found| found.name.as_str());
            assert_eq!(name, expected, "{disposition} {path}: {found:?}");
        }
        let url = "http://127.0.0.1/a.srt";
        for name in ["..", "a/b.srt", r"a\b.srt", "a:b", "CON", "a\nb", ""] {
            let refused = home.try_web(url, name, 1, None).await;
            assert!(
                matches!(&refused, Err(f) if f.kind == FailureKind::Refused),
                "{name:?}: {refused:?}"
            );
        }
        let refused = home.try_web(url, "a.srt", 1, Some("abc")).await;
        assert!(matches!(refused, Err(f) if f.kind == FailureKind::Refused));
        assert!(home.jobs().await.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_not_the_whole_plain_file_is_refused() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_local().await;
        let no_size = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabc".to_vec();
        let missing = b"HTTP/1.1 404 secret\r\nContent-Length: 0\r\n\r\n".to_vec();
        for (reply, why) in [
            (no_size, "how large"),
            (missing, "status 404"),
            (
                claiming(3, "Content-Encoding: gzip\r\n", b"abc"),
                "compressed",
            ),
        ] {
            let (server, _visits) = serving(reply);
            let failure = home.look(&link(server, "a.srt")).await.expect_err(why);
            assert!(failure.message.contains(why), "{failure:?}");
            assert!(!failure.message.contains("secret"), "{failure:?}");
        }
        for (reply, why) in [
            (claiming(4, "", b"abcd"), "has 4 bytes now, not 3"),
            (claiming(2, "", b"ab"), "has 2 bytes now, not 3"),
        ] {
            let (server, _visits) = serving(reply);
            let id = home.add_web(&link(server, "a.srt"), "a.srt", 3, None).await;
            let problem = home.fails(&id).await;
            assert!(problem.contains(why), "{problem}");
        }
        // What comes after the size that the server gave is not taken.
        let (server, _visits) = serving(claiming(3, "", b"abcd"));
        let id = home.add_web(&link(server, "a.txt"), "a.txt", 3, None).await;
        home.wait_for(&id, |state| state == JobState::Held).await;
        let kept = fs::read(home.files_dir(&id).join("a.txt")).expect("read");
        assert_eq!(kept, b"abc");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_a_refused_address_ends_the_question_and_the_job() {
    bounded(async {
        let home = Home::new();
        let (target, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
        let redirect = redirect_to(&link(target, "a.srt"));
        let (server, _asked) = tcp_server(Ipv4Addr::new(127, 0, 0, 2), Some(redirect));
        let rules = Rules {
            address: ONLY_SECOND,
            ..local()
        };
        let network = Network::Peers(vec![]);
        home.start_web(NO_THREAT, rules, network, no_vpn_lock())
            .await;
        let url = link(server, "a.srt");
        let failure = home.look(&url).await.expect_err("redirected");
        assert!(failure.message.contains("redirected"), "{failure:?}");
        assert!(!failure.message.contains("secret"), "{failure:?}");
        let id = home.add_web(&url, "a.srt", 3, None).await;
        assert!(home.fails(&id).await.contains("redirected"));
        assert!(visits.try_recv().is_err());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_public_https_links_are_asked_or_added() {
    bounded(async {
        let home = Home::new();
        let network = Network::Peers(vec![]);
        home.start_web(NO_THREAT, Rules::public(), network, no_vpn_lock())
            .await;
        for (url, why) in [
            ("http://example.org/a.srt?key=secret", "https"),
            ("ftp://example.org/a.srt", "https"),
            ("https://192.168.1.1/a.srt?key=secret", "address"),
            ("https://127.0.0.1/a.srt", "address"),
            ("https://[::1]/a.srt", "address"),
            ("https://secret@example.org/a.srt", "user name"),
            ("https://example.org/a.Torrent?key=secret", ".torrent"),
            ("https://example.org/a%2Etorrent", ".torrent"),
            ("secret", "not a link"),
        ] {
            let asked = home.look(url).await.expect_err(url);
            let added = home.try_web(url, "a.srt", 1, None).await.expect_err(url);
            for failure in [asked, added] {
                assert_eq!(failure.kind, FailureKind::Refused, "{url}");
                assert!(failure.message.contains(why), "{url}: {failure:?}");
                assert!(!failure.message.contains("secret"), "{failure:?}");
            }
        }
        assert!(home.jobs().await.is_empty());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_vpn_lock_asks_nobody_and_the_job_waits() {
    bounded(async {
        let home = Home::new();
        let (server, visits) = serving(answer("abc"));
        // The adapter of the lock is not there.
        let vpn = Pc::default().sources(Some(VPN));
        home.start_web(NO_THREAT, local(), Network::Peers(vec![]), vpn)
            .await;
        let url = link(server, "a.srt");
        let failure = home.look(&url).await.expect_err("held");
        assert!(failure.message.contains("not connected"), "{failure:?}");
        let id = home.add_web(&url, "a.srt", 3, None).await;
        assert!(visits.recv_timeout(SILENCE).is_err());
        home.assert_waits(&id, "not connected").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn no_byte_comes_after_the_lock_changes() {
    bounded(async {
        let home = Home::new();
        let (relay, url, size) = slow_file(Duration::from_millis(20)).await;
        let vpn = Pc::default().sources(None);
        home.start_web(NO_THREAT, local(), Network::Peers(vec![]), vpn)
            .await;
        let id = home.add_web(&url, "slow.srt", size, None).await;
        home.verified_at_least(&id, size / 10).await;
        assert!(home.status(&id).await.peers.is_none());

        home.lock_to(Some(VPN)).await;
        home.assert_waits(&id, "not connected").await;
        let length = || fs::metadata(home.files_dir(&id).join("slow.srt")).map(|m| m.len());
        let written = length().expect("file");
        assert!(written < size);
        home.gone(&relay).await;
        let accepted = relay.accepted();
        tokio::time::sleep(SILENCE).await;
        assert_eq!(relay.accepted(), accepted);
        assert_eq!(length().expect("file"), written);
        home.lock_to(None).await;
        home.completes(&id).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pause_cancel_and_delete_let_go_of_the_file() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_local().await;
        let (relay, url, size) = slow_file(Duration::from_millis(20)).await;
        let id = home.add_web(&url, "slow.srt", size, None).await;
        home.verified_at_least(&id, size / 10).await;

        let again = home.try_web(&format!("{url}#part"), "b.srt", 1, None).await;
        assert!(matches!(again, Err(f) if f.message.contains("already in the queue")));
        for request in [
            Request::Files { id: id.clone() },
            Request::Select {
                id: id.clone(),
                files: vec![0],
            },
        ] {
            let failure = home.ask(request).await.expect_err("one file");
            assert!(failure.message.contains("only one file"), "{failure:?}");
        }

        // Windows renames no folder with an open file in it.
        let moved = home.root.path().join("moved");
        let closed = |id: &str| {
            fs::rename(home.files_dir(id), &moved).expect("no open file");
            fs::rename(&moved, home.files_dir(id)).expect("back");
        };
        home.pause(&id).await;
        closed(&id);
        home.gone(&relay).await;
        home.assert_waits(&id, "paused").await;

        home.resume(&id).await;
        home.verified_at_least(&id, size / 10).await;
        let cancel = Request::Cancel { id: id.clone() };
        assert_eq!(home.ask(cancel).await, Ok(Response::Cancelled));
        closed(&id);
        home.gone(&relay).await;

        let id = home.add_web(&url, "slow.srt", size, None).await;
        home.verified_at_least(&id, size / 10).await;
        let delete = Request::Delete {
            id: id.clone(),
            downloads: false,
            torrent: false,
        };
        let deleted = home.ask(delete).await;
        assert!(
            matches!(deleted, Ok(Response::Deleted { .. })),
            "{deleted:?}"
        );
        assert!(!home.config.quarantine_dir.join(&id).exists());
        home.gone(&relay).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_pauses_a_web_download() {
    bounded(async {
        let home = Home::new();
        let worker = home.start_local().await;
        let (_relay, url, size) = slow_file(Duration::from_millis(5)).await;
        let id = home.add_web(&url, "slow.srt", size, None).await;
        home.verified_at_least(&id, 1).await;
        worker.torrents.fail_write("no space (os error 112)");
        home.wait_for(&id, |state| state == JobState::Queued).await;
        assert_eq!(home.job(&id).await.paused, Some(PauseReason::DiskFull));
        home.resume(&id).await;
        home.completes(&id).await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_server_is_named_as_the_reason() {
    bounded(async {
        let home = Home::new();
        // Says that a file comes, and then nothing.
        let silent = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("listen");
        let address = silent.local_addr().expect("address");
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut stream, _) = silent.accept().await.expect("accept");
            // An answer that is slower than the limit is not yet the silence that is meant.
            tokio::time::sleep(Duration::from_millis(1500)).await;
            stream
                .write_all(&claiming(3, "", b"a"))
                .await
                .expect("write");
            std::future::pending::<()>().await;
        });
        let mut opened = home.open(NO_THREAT, Network::Peers(vec![])).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.links = local();
        worker.stall_limit = Duration::from_secs(1);
        Home::serve(opened);
        let id = home
            .add_web(&link(address, "a.srt"), "a.srt", 3, None)
            .await;
        let status = loop {
            let status = home.status(&id).await;
            if status.waiting.is_some() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        assert_eq!(status.waiting.as_deref(), Some("the server sends nothing"));
        assert_eq!(status.cause, Some(ipc::Cause::NoAnswer));
        assert_eq!(status.progress.map(|p| p.done_bytes), Some(1));
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_and_a_web_download_share_one_limit() {
    bounded(async {
        let mut home = Home::new();
        home.config.download_limit_kbps = NonZeroU32::new(64);
        let content = "0123456789abcdef".repeat(192 * 64);
        let torrent = home.torrent("Shared", &[("a.srt", &content)]).await;
        let (_seeder, peer) = peer(&[&torrent], None).await;
        let (server, _visits) = serving(answer(&content));
        let network = Network::Peers(vec![peer]);
        home.start_web(NO_THREAT, local(), network, no_vpn_lock())
            .await;
        let started = Instant::now();
        let size = content.len() as u64;
        let web = home
            .add_web(&link(server, "a.srt"), "a.srt", size, None)
            .await;
        let other = home.add(torrent.source(), None).await;
        let ended = |state| matches!(state, JobState::Checking | JobState::Done | JobState::Held);
        home.wait_for(&web, ended).await;
        home.wait_for(&other, ended).await;
        // Six seconds' worth, of which one may go at once. Each alone would take two.
        let taken = started.elapsed();
        assert!(taken >= Duration::from_secs(4), "{taken:?}");
    })
    .await;
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_link_on_the_way_to_the_file_is_refused() {
    bounded(async {
        let home = Home::new();
        let vpn = Pc::default().sources(Some(VPN));
        home.start_web(NO_THREAT, local(), Network::Peers(vec![]), vpn)
            .await;
        let (server, _visits) = serving(answer("abc"));
        let id = home.add_web(&link(server, "a.srt"), "a.srt", 3, None).await;
        let elsewhere = home.root.path().join("elsewhere");
        fs::create_dir(&elsewhere).expect("create dir");
        fs::create_dir_all(home.config.quarantine_dir.join(&id)).expect("create dir");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&home.files_dir(&id), &elsewhere])
            .output()
            .expect("run mklink");
        assert!(made.status.success(), "{made:?}");
        home.lock_to(None).await;
        assert!(home.fails(&id).await.contains("link or junction"));
        assert!(!elsewhere.join("a.srt").exists());
        fs::remove_dir(home.files_dir(&id)).expect("remove junction");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_learns_nothing_but_the_link() {
    bounded(async {
        use std::io::{Read, Write};
        let home = Home::new();
        let _worker = home.start_local().await;
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let address = listener.local_addr().expect("address");
        let served = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for reply in [redirect_to("/b.srt"), claiming(1, "", b"x")] {
                let (mut stream, _) = listener.accept().expect("accept");
                let (mut request, mut byte) = (Vec::new(), [0]);
                while !request.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).expect("read");
                    request.extend(byte);
                }
                stream.write_all(&reply).expect("write");
                requests.push(String::from_utf8(request).expect("text").to_lowercase());
            }
            requests
        });
        let found = home.look(&link(address, "a.srt")).await.expect("found");
        assert_eq!(found.name, "a.srt");
        for request in served.join().expect("server") {
            assert!(request.contains("accept-encoding: identity"), "{request}");
            assert!(!request.contains("referer"), "{request}");
            assert!(!request.contains("cookie"), "{request}");
        }
    })
    .await;
}

const BLOCK: usize = 16 << 20;

/// Answers one request per reply, and tells what was asked. With `true` the connection stays open.
fn scripted(replies: Vec<(Vec<u8>, bool)>) -> (SocketAddr, Receiver<String>) {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
    let address = listener.local_addr().expect("address");
    let (asked, requests) = channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        for (reply, open) in replies {
            let (mut stream, _) = listener.accept().expect("accept");
            let (mut request, mut byte) = (Vec::new(), [0]);
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).expect("read");
                request.extend(byte);
            }
            let text = String::from_utf8(request).expect("text").to_lowercase();
            let _ = asked.send(text);
            // The worker can hang up first.
            let _ = stream.write_all(&reply);
            if open {
                kept.push(stream);
            }
        }
        std::thread::park();
    });
    (address, requests)
}

/// More than one block, and no two places alike.
fn large(seed: u32) -> Vec<u8> {
    let words = (seed..).take((BLOCK + (1 << 20)) / 4);
    words.flat_map(u32::to_le_bytes).collect()
}

/// The whole file is announced, but only one block and a bit of it come.
fn cut_off(content: &[u8], headers: &str) -> Vec<u8> {
    claiming(content.len(), headers, &content[..BLOCK + 1000])
}

fn part(first: usize, total: usize, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {first}-{}/{total}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        total - 1,
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn status(code: u16) -> Vec<u8> {
    format!("HTTP/1.1 {code} secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn sha256_of(content: &[u8]) -> String {
    let hash = digest(&SHA256, content);
    hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

impl Home {
    /// A worker whose waits are a hundredth of the real ones.
    async fn start_retrying(&self) -> Arc<Worker<FakeScanner>> {
        let mut opened = self.open(NO_THREAT, Network::Peers(vec![])).await;
        let worker = Arc::get_mut(&mut opened.0).expect("not shared yet");
        worker.links = local();
        worker.stall_limit = Duration::from_millis(600);
        Self::serve(opened)
    }

    /// The type is held, so the file stays where its content can be read.
    async fn keeps(&self, id: &str, content: &[u8]) {
        self.wait_for(id, |state| state == JobState::Held).await;
        let kept = fs::read(self.files_dir(id).join("a.txt")).expect("read");
        assert!(kept == content, "{} bytes, not the file", kept.len());
    }
}

fn assert_asks_for_the_rest(request: &str, validator: &str) {
    assert!(
        request.contains(&format!("range: bytes={BLOCK}-\r\n"))
            && request.contains(&format!("if-range: {validator}\r\n")),
        "{request}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_download_asks_only_for_the_rest() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_retrying().await;
        let content = large(0);
        let size = content.len();
        let (server, requests) = scripted(vec![
            (cut_off(&content, "ETag: \"v1\"\r\n"), false),
            (status(503), false),
            (part(BLOCK, size, &content[BLOCK..]), false),
        ]);
        let hash = sha256_of(&content);
        let url = link(server, "a.txt");
        let id = home.add_web(&url, "a.txt", size as u64, Some(&hash)).await;
        home.keeps(&id, &content).await;
        assert!(!requests.recv().expect("first").contains("range:"));
        for _ in 0..2 {
            assert_asks_for_the_rest(&requests.recv().expect("again"), "\"v1\"");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_file_or_no_validator_starts_at_the_first_byte() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_retrying().await;
        let (old, new) = (large(0), large(7));
        let size = new.len();
        for headers in ["ETag: \"v1\"\r\n", "ETag: W/\"v1\"\r\n"] {
            let (server, requests) = scripted(vec![
                (cut_off(&old, headers), false),
                (claiming(size, "ETag: \"v2\"\r\n", &new), false),
            ]);
            let url = link(server, "a.txt");
            let id = home.add_web(&url, "a.txt", size as u64, None).await;
            home.keeps(&id, &new).await;
            requests.recv().expect("first");
            let again = requests.recv().expect("again");
            // A weak tag counts as none.
            assert_eq!(again.contains("range:"), !headers.contains("W/"), "{again}");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_part_or_status_fails_the_job() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_retrying().await;
        let content = large(0);
        let size = content.len();
        for (reply, why) in [
            (part(0, size, &content), "another part"),
            (part(BLOCK, size + 1, &content[BLOCK..]), "has changed"),
            (part(BLOCK, BLOCK + 10, b"0123456789"), "has changed"),
            (status(404), "status 404"),
            (status(416), "status 416"),
        ] {
            let (server, _requests) = scripted(vec![
                (cut_off(&content, "ETag: \"v1\"\r\n"), false),
                (reply, false),
            ]);
            let url = link(server, "a.txt");
            let id = home.add_web(&url, "a.txt", size as u64, None).await;
            let problem = home.fails(&id).await;
            assert!(problem.contains(why), "{why}: {problem}");
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_download_goes_on() {
    bounded(async {
        let home = Home::new();
        let _worker = home.start_local().await;
        let content = large(0);
        let size = content.len();
        let date = "Fri, 25 Dec 2026 00:00:00 GMT";
        let headers = format!("ETag: W/\"v1\"\r\nLast-Modified: {date}\r\n");
        let (server, requests) = scripted(vec![
            (cut_off(&content, &headers), true),
            (part(BLOCK, size, &content[BLOCK..]), false),
        ]);
        let url = link(server, "a.txt");
        let id = home.add_web(&url, "a.txt", size as u64, None).await;
        home.verified_at_least(&id, BLOCK as u64 + 1000).await;
        home.pause(&id).await;
        home.assert_waits(&id, "paused").await;
        home.resume(&id).await;
        home.keeps(&id, &content).await;
        requests.recv().expect("first");
        let date = date.to_lowercase();
        assert_asks_for_the_rest(&requests.recv().expect("again"), &date);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_worker_cuts_at_the_boundary_and_goes_on() {
    bounded(async {
        let home = Home::new();
        let content = large(0);
        let size = content.len();
        let (server, requests) = scripted(vec![(part(BLOCK, size, &content[BLOCK..]), false)]);
        let web = queue::WebSource {
            url: link(server, "a.txt"),
            sha256: None,
            validator: Some("\"v1\"".to_owned()),
        };
        let mut saved = Queue::open(&home.config.state_dir).expect("open");
        let added = saved.add_web(web, "a.txt".to_owned(), size as u64, |_| false);
        let id = added.expect("added");
        drop(saved);
        // What lies behind the boundary may not have reached the disk.
        let mut on_disk = content[..BLOCK].to_vec();
        on_disk.resize(BLOCK + 500, 0);
        fs::create_dir_all(home.files_dir(&id)).expect("create dir");
        fs::write(home.files_dir(&id).join("a.txt"), on_disk).expect("write");

        let _worker = home.start_local().await;
        home.keeps(&id, &content).await;
        assert_asks_for_the_rest(&requests.recv().expect("asked"), "\"v1\"");
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_ends_a_wait_at_once() {
    bounded(async {
        let home = Home::new();
        // With the real times, the next try is 2 s away.
        let _worker = home.start_local().await;
        let (server, requests) = scripted(vec![(status(503), false)]);
        let url = link(server, "a.srt");
        let id = home.add_web(&url, "a.srt", 3, None).await;
        requests.recv().expect("asked");
        // Said before the 30 s are over, as the server has answered that it cannot.
        while home.status(&id).await.waiting.as_deref() != Some("the server sends nothing") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let started = Instant::now();
        let delete = Request::Delete {
            id,
            downloads: false,
            torrent: false,
        };
        let deleted = home.ask(delete).await;
        assert!(
            matches!(deleted, Ok(Response::Deleted { .. })),
            "{deleted:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    })
    .await;
}
