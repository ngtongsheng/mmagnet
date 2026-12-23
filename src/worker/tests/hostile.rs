//! Torrents, peers and trackers that try to crash the worker or to fill its memory.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;
use std::thread;

use librqbit::storage::{BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage};
use librqbit::{Magnet, ManagedTorrentShared, TorrentMetadata, torrent_from_bytes};
use librqbit_core::torrent_metainfo::MAX_FILES;

use super::*;

const PIECE: usize = 16 << 10;
/// Both as in `vendor/librqbit/src/peer_info_reader/mod.rs`.
const MAX_METADATA: usize = 16 << 20;
const MAX_LOOKUP: usize = 64 << 20;
/// As in `vendor/librqbit-tracker-comms/src/tracker_comms.rs`.
const MAX_TRACKER_REPLY: usize = 2 << 20;
const MAX_TRACKERS: usize = 200;

const ZERO_PIECE_LENGTH: &[u8] = b"d4:infod5:filesld6:lengthi5e4:pathl5:a.mkveee4:name4:test\
    12:piece lengthi0e6:pieces20:aaaaaaaaaaaaaaaaaaaaee";

fn info_hash(torrent: &[u8]) -> String {
    let parsed = torrent_from_bytes(torrent).expect("parse");
    parsed.info_hash.as_string()
}

/// What a peer sends for a magnet link: the torrent without the outer dictionary.
fn info(torrent: &[u8]) -> Vec<u8> {
    let info = torrent.strip_prefix(b"d4:info").expect("info first");
    info.strip_suffix(b"e").expect("nothing after it").to_vec()
}

fn magnet(torrent: &[u8]) -> Source {
    Source::Magnet(format!("magnet:?xt=urn:btih:{}", info_hash(torrent)))
}

/// One-byte files, all in one piece.
fn many_files(count: usize) -> Vec<u8> {
    let files: String = (0..count)
        .map(|n| {
            let name = format!("{n}.srt");
            format!("d6:lengthi1e4:pathl{}:{name}ee", name.len())
        })
        .collect();
    format!(
        "d4:infod5:filesl{files}e4:name4:many12:piece lengthi1048576e\
         6:pieces20:aaaaaaaaaaaaaaaaaaaaee"
    )
    .into_bytes()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// The worker asked for this piece of the metadata.
    Request(usize),
    Closed,
}

/// A peer that claims metadata of `claimed` bytes. `piece` gives the content of a piece, or
/// nothing to leave the request open. The connection is kept alive meanwhile.
fn metadata_peer(
    claimed: usize,
    piece: impl Fn(usize) -> Option<Vec<u8>> + Send + 'static,
) -> (SocketAddr, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
    let address = listener.local_addr().expect("address");
    let (seen, receiver) = mpsc::channel();
    thread::spawn(move || {
        while let Ok((stream, _)) = listener.accept() {
            // An error means that the worker hung up.
            let _ = serve_metadata(stream, claimed, &piece, &seen);
            // Not every test listens.
            let _ = seen.send(Seen::Closed);
        }
    });
    (address, receiver)
}

fn serve_metadata(
    mut stream: TcpStream,
    claimed: usize,
    piece: &impl Fn(usize) -> Option<Vec<u8>>,
    seen: &mpsc::Sender<Seen>,
) -> io::Result<()> {
    const OUR_ID: u8 = 7;
    const THEIR_ID: u8 = 3;

    let mut writer = stream.try_clone()?;
    let mut send = |id: u8, content: &[u8]| {
        let length = u32::try_from(content.len() + 2).expect("length");
        let mut message = length.to_be_bytes().to_vec();
        message.extend([20, id]);
        message.extend(content);
        writer.write_all(&message)
    };
    let mut handshake = [0; 68];
    stream.read_exact(&mut handshake)?;
    // The same torrent and the extension protocol, but another peer.
    handshake[20..28].copy_from_slice(&[0, 0, 0, 0, 0, 0x10, 0, 0]);
    handshake[48..].fill(b'p');
    stream.write_all(&handshake)?;
    let hello = format!("d1:md11:ut_metadatai{OUR_ID}ee13:metadata_sizei{claimed}ee");
    send(0, hello.as_bytes())?;

    let mut alive = stream.try_clone()?;
    thread::spawn(move || {
        while alive.write_all(&[0; 4]).is_ok() {
            thread::sleep(Duration::from_secs(2));
        }
    });
    loop {
        let mut length = [0; 4];
        stream.read_exact(&mut length)?;
        let mut message = vec![0; u32::from_be_bytes(length) as usize];
        stream.read_exact(&mut message)?;
        if !message.starts_with(&[20, OUR_ID]) {
            continue;
        }
        let request = String::from_utf8_lossy(&message[2..]).into_owned();
        let (_, number) = request.split_once("5:piecei").expect("piece");
        let (number, _) = number.split_once('e').expect("number");
        let number: usize = number.parse().expect("number");
        if let Some(content) = piece(number) {
            let mut data =
                format!("d8:msg_typei1e5:piecei{number}e10:total_sizei{claimed}ee").into_bytes();
            data.extend(content);
            send(THEIR_ID, &data)?;
        }
        let _ = seen.send(Seen::Request(number));
    }
}

/// A peer that has the metadata of this torrent.
fn honest_peer(torrent: &[u8]) -> SocketAddr {
    let info = info(torrent);
    let size = info.len();
    let (address, _) = metadata_peer(size, move |n| info.chunks(PIECE).nth(n).map(<[u8]>::to_vec));
    address
}

async fn refused(home: &Home, source: Source) -> String {
    match home.ask(Request::Preview { source }).await {
        Err(Failure { kind, message }) => {
            assert_eq!(kind, FailureKind::Refused, "{message}");
            message
        }
        Ok(other) => panic!("not refused: {other:?}"),
    }
}

async fn rejected(home: &Home, source: Source) -> String {
    let id = home.add(source, None).await;
    let job = home.wait_for(&id, JobState::is_final).await;
    assert_eq!(job.state, JobState::Rejected, "{job:?}");
    job.detail.expect("detail")
}

async fn listed(home: &Home, source: Source) -> usize {
    match home.ask(Request::Preview { source }).await {
        Ok(Response::Preview(preview)) => preview.files.len(),
        other => panic!("no preview: {other:?}"),
    }
}

/// The torrent is refused for this reason, both as a file and as a magnet link.
async fn assert_refused(torrent: &[u8], reason: &str) {
    let home = Home::new();
    home.start(NO_THREAT, vec![honest_peer(torrent)]).await;
    for source in [Source::Torrent(torrent.to_vec()), magnet(torrent)] {
        let message = refused(&home, source.clone()).await;
        assert!(message.contains(reason), "{message}");
        let detail = rejected(&home, source).await;
        assert!(detail.contains(reason), "{detail}");
    }
    assert!(!home.config.quarantine_dir.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_piece_length_of_zero_is_refused() {
    bounded(assert_refused(ZERO_PIECE_LENGTH, "piece length")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_needs_a_hash_for_every_piece() {
    bounded(async {
        let length = 3 * PIECE as u64;
        let enough = raw_torrent(&["a.srt"], length, PIECE as u64);
        let home = Home::new();
        home.start(NO_THREAT, vec![]).await;
        assert_eq!(listed(&home, Source::Torrent(enough.clone())).await, 1);

        let text = String::from_utf8(enough).expect("text");
        let one_more = text.replace("lengthi49152e", "lengthi49153e");
        assert_ne!(one_more, text);
        assert_refused(one_more.as_bytes(), "piece hashes").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_has_a_largest_number_of_files() {
    bounded(async {
        let home = Home::new();
        home.start(NO_THREAT, vec![]).await;
        let most = Source::Torrent(many_files(MAX_FILES));
        assert_eq!(listed(&home, most).await, MAX_FILES);
        assert_refused(&many_files(MAX_FILES + 1), "files").await;
    })
    .await;
}

#[test]
fn a_torrent_file_has_a_largest_size() {
    let sized = |size: usize| {
        let mut torrent = raw_torrent(&["a.srt"], 5, 16 << 10);
        torrent.pop();
        // Eight digits, a colon and the last `e`.
        let padding = size - torrent.len() - "7:padding".len() - 10;
        torrent.extend(format!("7:padding{padding:08}:{}e", "x".repeat(padding)).into_bytes());
        assert_eq!(torrent.len(), size);
        torrent
    };
    let folder = tempfile::tempdir().expect("temp dir");
    let file = folder.path().join("a.torrent");
    for (size, accepted) in [
        (ipc::MAX_TORRENT_BYTES, true),
        (ipc::MAX_TORRENT_BYTES + 1, false),
    ] {
        let torrent = sized(size);
        fs::write(&file, &torrent).expect("write");
        assert_eq!(Source::read(&file).is_ok(), accepted);
        assert_eq!(parse_added(torrent).is_ok(), accepted);
    }
}

#[test]
fn a_magnet_link_selects_a_limited_number_of_files() {
    let link = "magnet:?xt=urn:btih:a621779b5e3d486e127c3efbca9b6f8d135f52e5&so=0-";
    for last in [(1 << 20) - 1, usize::MAX] {
        let magnet = Magnet::parse(&format!("{link}{last}")).expect("parse");
        assert_eq!(magnet.get_select_only().expect("files").len(), 1 << 20);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ten_mebibytes_of_metadata_arrive_from_a_peer() {
    bounded(async {
        let pieces = (10 << 20) / 20;
        let torrent = raw_torrent(&["a.mkv"], (pieces * PIECE) as u64, PIECE as u64);
        assert!(torrent.len() > 10 << 20);
        let home = Home::new();
        home.start(NO_THREAT, vec![honest_peer(&torrent)]).await;
        assert_eq!(listed(&home, magnet(&torrent)).await, 1);
    })
    .await;
}

/// Looks for metadata at these peers until the test ends.
async fn look_up(home: &Home, peers: Vec<SocketAddr>) {
    let worker = home.start(NO_THREAT, peers).await;
    tokio::spawn(async move {
        let link = format!("magnet:?xt=urn:btih:{}", "ab".repeat(20));
        let found = worker.torrents.line().fetch(&link).await;
        assert!(found.is_err(), "nobody has it");
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_may_claim_metadata_up_to_a_limit() {
    let home = Home::new();
    let (at, at_limit) = metadata_peer(MAX_METADATA, |_| None);
    let (above, above_limit) = metadata_peer(MAX_METADATA + 1, |_| None);
    look_up(&home, vec![at, above]).await;
    assert_eq!(at_limit.recv_timeout(LIMIT), Ok(Seen::Request(0)));
    assert_eq!(above_limit.recv_timeout(LIMIT), Ok(Seen::Closed));
    // A claim alone does not make the worker ask for everything at once.
    thread::sleep(Duration::from_secs(1));
    assert_eq!(at_limit.try_iter().count(), 15);
}

/// Peers that send all but the last piece of the largest metadata. Returns how many of them the
/// worker dropped.
async fn dropped_of(peers: usize) -> usize {
    let home = Home::new();
    let last = MAX_METADATA / PIECE - 1;
    let (addresses, seen): (Vec<_>, Vec<_>) = (0..peers)
        .map(|_| metadata_peer(MAX_METADATA, move |n| (n != last).then(|| vec![0; PIECE])))
        .unzip();
    look_up(&home, addresses).await;
    let ends = seen.iter().map(|seen| {
        let end = |event: &Seen| [Seen::Request(last), Seen::Closed].contains(event);
        loop {
            let event = seen.recv_timeout(LIMIT).expect("event");
            if end(&event) {
                return event;
            }
        }
    });
    let ends: Vec<_> = ends.collect();
    thread::sleep(Duration::from_secs(1));
    let closed = |(end, seen): (&Seen, &mpsc::Receiver<Seen>)| {
        *end == Seen::Closed || seen.try_iter().any(|event| event == Seen::Closed)
    };
    ends.iter().zip(&seen).filter(|pair| closed(*pair)).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn all_peers_of_a_lookup_share_a_memory_limit() {
    let fitting = MAX_LOOKUP / MAX_METADATA;
    assert_eq!(dropped_of(fitting).await, 0);
    assert_eq!(dropped_of(fitting + 1).await, 1);
}

/// A tracker on this machine, and a lookup that asks it. Every connection is handed to `answer`
/// after its request line was read.
async fn ask_tracker(
    trackers: usize,
    answer: impl Fn(TcpStream, String) + Send + Sync + 'static,
) -> Arc<Session> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
    let port = listener.local_addr().expect("address").port();
    let answer = Arc::new(answer);
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let answer = answer.clone();
            thread::spawn(move || {
                let mut request = Vec::new();
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") {
                    if stream.read_exact(&mut byte).is_err() {
                        return;
                    }
                    request.extend(byte);
                }
                let request = String::from_utf8(request).expect("request");
                answer(stream, request);
            });
        }
    });
    let options = SessionOptions {
        dht: None,
        disable_local_service_discovery: true,
        listen: None,
        ..Default::default()
    };
    let session = Session::new_with_opts(PathBuf::from("unused"), options)
        .await
        .expect("session");
    let mut link = format!("magnet:?xt=urn:btih:{}", "ab".repeat(20));
    for n in 0..trackers {
        link += &format!("&tr=http%3A%2F%2F127.0.0.1%3A{port}%2F{n}");
    }
    let asking = session.clone();
    tokio::spawn(async move {
        let options = AddTorrentOptions {
            list_only: true,
            ..Default::default()
        };
        let found = asking.add_torrent(AddTorrent::from_url(link), Some(options));
        assert!(found.await.is_err(), "nobody has it");
    });
    session
}

const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_that_never_stops_sending_is_cut_off() {
    let sent = Arc::new(AtomicU64::new(0));
    let (cut, was_cut) = mpsc::channel();
    let counter = sent.clone();
    let _session = ask_tracker(1, move |mut stream, _| {
        let mut chunk = OK;
        while stream.write_all(chunk).is_ok() {
            counter.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            chunk = &[b'x'; 64 << 10];
        }
        let _ = cut.send(());
    })
    .await;
    // Sooner than the time limit for a request, so it was the size.
    let waited = was_cut.recv_timeout(Duration::from_secs(15));
    assert!(waited.is_ok(), "still reading");
    // The system buffers some of it.
    let sent = sent.load(Ordering::Relaxed);
    assert!(sent < 5 * MAX_TRACKER_REPLY as u64, "{sent} bytes");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_reply_is_read_up_to_the_size_limit() {
    for (size, accepted) in [(MAX_TRACKER_REPLY, true), (MAX_TRACKER_REPLY + 1, false)] {
        let peer = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("listen");
        let port = peer.local_addr().expect("address").port();
        let (contacted, was_contacted) = mpsc::channel();
        thread::spawn(move || {
            if peer.accept().is_ok() {
                let _ = contacted.send(());
            }
        });
        let _session = ask_tracker(1, move |mut stream, _| {
            let mut reply = b"d8:intervali1800e5:peers6:\x7f\0\0\x01".to_vec();
            reply.extend(port.to_be_bytes());
            let padding = size - reply.len() - "7:zzzzzzz".len() - 10;
            let filler = "x".repeat(padding);
            reply.extend(format!("7:zzzzzzz{padding:08}:{filler}e").into_bytes());
            assert_eq!(reply.len(), size);
            // Fails if the worker stops reading.
            let _ = stream.write_all(&[OK, &reply].concat());
        })
        .await;
        let wait = Duration::from_secs(if accepted { 15 } else { 3 });
        assert_eq!(was_contacted.recv_timeout(wait).is_ok(), accepted, "{size}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tracker_that_never_answers_is_given_up() {
    let (ended, has_ended) = mpsc::channel();
    let _session = ask_tracker(1, move |mut stream, _| {
        let asked = Instant::now();
        // Returns once the worker hangs up.
        let _ = stream.read(&mut [0]);
        let _ = ended.send(asked.elapsed());
    })
    .await;
    let waited = has_ended.recv_timeout(LIMIT).expect("still waiting");
    let expected = Duration::from_secs(15)..Duration::from_secs(25);
    assert!(expected.contains(&waited), "{waited:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_limited_number_of_trackers_is_asked() {
    let (asked, requests) = mpsc::channel();
    let _session = ask_tracker(MAX_TRACKERS + 1, move |_, request| {
        let _ = asked.send(request);
    })
    .await;
    for _ in 0..MAX_TRACKERS {
        requests.recv_timeout(LIMIT).expect("request");
    }
    // Sooner than the first retry.
    let more = requests.recv_timeout(Duration::from_secs(2));
    assert!(more.is_err(), "{more:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panic_ends_only_its_request_or_job() {
    bounded(async {
        let home = Home::new();
        home.start_on(NO_THREAT, Network::Broken).await;
        let torrent = raw_torrent(&["a.srt"], 5, 16 << 10);
        let source = magnet(&torrent);
        let failure = home.ask(Request::Preview { source }).await;
        let expected = Failure::new(FailureKind::Failed, panic::FAILED_ON_TORRENT);
        assert_eq!(failure, Err(expected));

        // One panics while it gets the file list, the other in the middle of the download.
        let other = raw_torrent(&["b.srt"], 5, 16 << 10);
        for source in [magnet(&torrent), Source::Torrent(other)] {
            let id = home.add(source, None).await;
            let job = home.wait_for(&id, JobState::is_final).await;
            assert_eq!(job.state, JobState::Failed);
            assert_eq!(job.detail.as_deref(), Some(panic::FAILED_ON_TORRENT));
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_too_long_is_an_error() {
    bounded(async {
        let home = Home::new();
        let new = NewJob {
            // JSON needs six characters for each.
            name: Some("\u{1}".repeat(12 << 20)),
            ..home.torrent("Long", &[("a.srt", "a")]).await.new_job()
        };
        plant(&home.config.state_dir, new, JobState::Done, vec![]);
        home.start(NO_THREAT, vec![]).await;
        let failure = home.ask(Request::List).await.expect_err("too long");
        assert!(failure.message.contains("too long"), "{failure:?}");
    })
    .await;
}

/// Stands for any bug in the engine that shows while it reads or writes a file.
#[derive(Clone, Copy)]
struct PanickingStorage {
    on_read: bool,
}

impl StorageFactory for PanickingStorage {
    type Storage = Self;

    fn create(&self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<Self> {
        Ok(*self)
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.boxed()
    }
}

impl TorrentStorage for PanickingStorage {
    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        Ok(())
    }

    fn pread_exact(&self, _: usize, _: u64, _: &mut [u8]) -> anyhow::Result<()> {
        assert!(!self.on_read, "broken storage");
        anyhow::bail!("nothing there yet")
    }

    fn pwrite_all(&self, _: usize, _: u64, _: &[u8]) -> anyhow::Result<()> {
        panic!("broken storage")
    }

    fn remove_file(&self, _: usize, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn remove_directory_if_empty(&self, _: &Path) -> anyhow::Result<()> {
        Ok(())
    }

    fn ensure_file_length(&self, _: usize, _: u64) -> anyhow::Result<()> {
        Ok(())
    }

    fn take(&self) -> anyhow::Result<Box<dyn TorrentStorage>> {
        Ok(Box::new(*self))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panic_inside_the_engine_fails_the_torrent() {
    bounded(async {
        let home = Home::new();
        let torrent = home.torrent("Show", &[("a.srt", "content")]).await;
        let (_seeder, address) = peer(&[&torrent], None).await;
        for on_read in [true, false] {
            let options = SessionOptions {
                dht: None,
                disable_trackers: true,
                disable_local_service_discovery: true,
                listen: None,
                ..Default::default()
            };
            let session = Session::new_with_opts(PathBuf::from("unused"), options)
                .await
                .expect("session");
            let options = AddTorrentOptions {
                initial_peers: Some(vec![address]),
                storage_factory: Some(PanickingStorage { on_read }.boxed()),
                ..Default::default()
            };
            let handle = session
                .add_torrent(AddTorrent::from_bytes(torrent.bytes.clone()), Some(options))
                .await
                .expect("add")
                .into_handle()
                .expect("handle");
            let error = loop {
                if let Some(error) = handle.stats().error {
                    break error;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            assert!(error.contains("rsmagnet failed on this torrent"), "{error}");
        }
    })
    .await;
}
