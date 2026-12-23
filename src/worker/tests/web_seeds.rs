//! Downloads from web seeds, and what a web seed must not be able to do.

use librqbit::storage::{BoxStorageFactory, StorageFactory, StorageFactoryExt, TorrentStorage};
use librqbit::{
    AddTorrentResponse, ManagedTorrent, ManagedTorrentShared, TorrentMetadata, WebSeedState,
    torrent_from_bytes,
};

use super::addresses::{ANY, ONLY_SECOND, SILENCE, guarded_session, link, tcp_server};
use super::*;
use crate::worker::pause::is_disk_full;

#[path = "../../../tests/support/web_server.rs"]
mod web_server;

use web_server::{Answers, WebServer};

/// Of the torrents that these tests make.
const PIECE: u64 = 16 << 10;

impl Torrent {
    fn with_web_seed(mut self, url: &str) -> Self {
        // The keys of the file are sorted, and this one is the last.
        assert_eq!(self.bytes.pop(), Some(b'e'));
        let list = format!("8:url-listl{}:{url}ee", url.len());
        self.bytes.extend(list.into_bytes());
        self
    }
}

impl Home {
    fn web_server(&self, answers: Answers) -> WebServer {
        WebServer::start(self.root.path().join("seed"), answers)
    }

    /// The content of each file of a job that has ended, by the file's name.
    async fn delivered(&self, id: &str) -> Vec<(String, String)> {
        let job = self.job(id).await;
        let read = |file: &JobFile| {
            let path = match &file.state {
                FileState::Clean { path } => path.clone(),
                // Files cannot leave quarantine on other systems yet.
                _ if !cfg!(windows) => {
                    let folder = self.files_dir(id);
                    file.path.iter().fold(folder, |path, part| path.join(part))
                }
                other => panic!("not delivered: {other:?}"),
            };
            let name = file.path.last().expect("name").clone();
            (name, fs::read_to_string(path).expect("read"))
        };
        let mut files: Vec<_> = job.files.iter().map(read).collect();
        files.sort();
        files
    }
}

/// About `size` bytes, no two pieces the same.
fn long_subtitles(name: &str, size: usize) -> String {
    let mut text = String::new();
    let mut number = 0;
    while text.len() < size {
        text += &subtitles(&format!("{name} {number}"));
        number += 1;
    }
    text
}

#[tokio::test(flavor = "multi_thread")]
async fn a_single_file_downloads_from_a_web_seed_without_any_peer() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("single", 300_000);
        let folder = home.root.path().join("seed");
        fs::create_dir(&folder).expect("create dir");
        let file = folder.join("single.srt");
        fs::write(&file, &content).expect("write");
        let options = CreateTorrentOptions {
            piece_length: Some(16 << 10),
            ..Default::default()
        };
        let created = create_torrent(&file, options, &BlockingSpawner::new(1))
            .await
            .expect("create torrent");
        let server = home.web_server(Answers::Exact);
        let torrent = Torrent {
            bytes: created.as_bytes().expect("encode").to_vec(),
            info_hash: created.info_hash().as_string(),
            folder,
        };
        let torrent = torrent.with_web_seed(&format!("{}single.srt", server.url()));

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        home.completes(&id).await;
        let expected = [("single.srt".to_owned(), content)];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn several_files_download_from_a_web_seed_without_any_peer() {
    bounded(async {
        let home = Home::new();
        let (first, second) = (long_subtitles("a", 90_000), long_subtitles("b", 50_000));
        let files = [
            ("a.srt", first.as_str()),
            ("Extra parts/b #1 100%.srt", second.as_str()),
        ];
        let server = home.web_server(Answers::Exact);
        let torrent = home.torrent("Some Show", &files).await;
        let torrent = torrent.with_web_seed(&server.url());

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        home.completes(&id).await;
        let expected = [
            ("a.srt".to_owned(), first),
            ("b #1 100%.srt".to_owned(), second),
        ];
        assert_eq!(home.delivered(&id).await, expected);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_web_seed_does_not_end_the_job_and_a_peer_completes_it() {
    for answers in [
        Answers::WholeFile,
        Answers::TooShort,
        Answers::NotFound,
        Answers::WrongData,
    ] {
        bounded(async {
            let home = Home::new();
            let content = long_subtitles("bad", 1 << 20);
            let server = home.web_server(answers);
            let torrent = home.torrent("Bad", &[("a.srt", &content)]).await;
            let torrent = torrent.with_web_seed(&server.url());
            // Slow enough for the web seed to be asked first.
            let (_peer, address) = peer(&[&torrent], NonZeroU32::new(512 << 10)).await;

            let _worker = home.start(NO_THREAT, vec![address]).await;
            let id = home.add(torrent.source(), None).await;
            home.completes(&id).await;
            assert!(!server.asked().is_empty(), "{answers:?}: never asked");
            let expected = [("a.srt".to_owned(), content)];
            assert_eq!(home.delivered(&id).await, expected, "{answers:?}");
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_data_alone_never_completes_a_job() {
    bounded(async {
        let home = Home::new();
        let content = long_subtitles("wrong", 100_000);
        let server = home.web_server(Answers::WrongData);
        let torrent = home.torrent("Wrong", &[("a.srt", &content)]).await;
        let torrent = torrent.with_web_seed(&server.url());

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), None).await;
        while server.asked().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(SILENCE).await;
        // Two pieces with a wrong hash were enough to drop the web seed.
        assert_eq!(server.asked().len(), 2);
        let status = home.status(&id).await;
        assert_eq!(status.job.state, JobState::Downloading);
        assert_eq!(status.progress.map(|progress| progress.done_bytes), Some(0));
        assert!(!home.config.output_dir.exists());
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_bytes_of_wanted_pieces_are_requested() {
    bounded(async {
        let home = Home::new();
        let contents = ["a", "b", "c"].map(|name| long_subtitles(name, 70_000));
        let files = [
            ("a.srt", contents[0].as_str()),
            ("b.srt", contents[1].as_str()),
            ("c.srt", contents[2].as_str()),
        ];
        let server = home.web_server(Answers::Exact);
        let torrent = home.torrent("Three", &files).await;
        let torrent = torrent.with_web_seed(&server.url());

        // Where each file begins and ends in the torrent, in the torrent's order.
        let parsed = torrent_from_bytes(&torrent.bytes).expect("torrent");
        let info = parsed.info.data.validate().expect("valid");
        let mut end = 0;
        let places: Vec<_> = info
            .iter_file_details()
            .map(|file| {
                let start = end;
                end += file.len;
                (file.filename.to_vec().join("/"), start, end)
            })
            .collect();
        // It shares its first and its last piece with the other two.
        let (name, start, end) = places[1].clone();
        let wanted = start / PIECE * PIECE..end.div_ceil(PIECE) * PIECE;

        let _worker = home.start(NO_THREAT, vec![]).await;
        let id = home.add(torrent.source(), Some(vec![1])).await;
        home.completes(&id).await;
        let content = fs::read_to_string(torrent.folder.join(&name)).expect("read");
        assert_eq!(home.delivered(&id).await, [(name, content)]);

        let mut requested = 0;
        for asked in server.asked() {
            let is_it = |place: &&(String, u64, u64)| asked.path == format!("Three/{}", place.0);
            let (_, offset, _) = places.iter().find(is_it).expect("a file of the torrent");
            let (first, last) = (offset + asked.first, offset + asked.last);
            assert!(
                wanted.contains(&first) && wanted.contains(&last),
                "{asked:?}"
            );
            requested += last - first + 1;
        }
        assert_eq!(requested, wanted.end - wanted.start);
    })
    .await;
}

/// Adds a torrent to a session of its own.
async fn added(session: &Arc<Session>, torrent: &Torrent, options: AddTorrentOptions) -> Added {
    let torrent = AddTorrent::from_bytes(torrent.bytes.clone());
    let added = session.add_torrent(torrent, Some(options)).await;
    added.expect("add").into_handle().expect("handle")
}

type Added = Arc<ManagedTorrent>;

#[tokio::test(flavor = "multi_thread")]
async fn a_web_seed_at_a_refused_address_gets_no_connection() {
    bounded(async {
        let home = Home::new();
        let (server, visits) = tcp_server(Ipv4Addr::LOCALHOST, None);
        let torrent = home.torrent("Refused", &[("a.srt", "content")]).await;
        let torrent = torrent.with_web_seed(&format!("http://{server}/"));
        let options = |folder: &str| AddTorrentOptions {
            output_folder: Some(
                home.root
                    .path()
                    .join(folder)
                    .to_str()
                    .expect("unicode")
                    .to_owned(),
            ),
            ..Default::default()
        };

        let session = guarded_session(ONLY_SECOND, None).await;
        let handle = added(&session, &torrent, options("refused")).await;
        let web_seed = loop {
            let web_seed = handle.web_seeds().remove(0);
            if web_seed.state == WebSeedState::Disabled {
                break web_seed;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let error = web_seed.last_error.expect("an error");
        assert!(error.contains("refused by the URL filter"), "{error}");
        tokio::time::sleep(SILENCE).await;
        assert!(visits.try_recv().is_err());
        session.stop().await;

        // The same without the rule, or the silence would prove nothing.
        let session = guarded_session(ANY, None).await;
        let _handle = added(&session, &torrent, options("allowed")).await;
        assert!(visits.recv_timeout(LIMIT).is_ok());
        session.stop().await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_torrent_file_made_from_a_magnet_link_keeps_its_web_seeds() {
    bounded(async {
        let home = Home::new();
        let torrent = home.torrent("Magnet", &[("a.srt", "content")]).await;
        let (_peer, address) = peer(&[&torrent], None).await;
        let session = guarded_session(ANY, None).await;
        let link = link(&torrent.info_hash, &[]) + "&ws=http%3A%2F%2Fweb.example%2Fa%20b%2F";
        let options = AddTorrentOptions {
            list_only: true,
            initial_peers: Some(vec![address]),
            ..Default::default()
        };
        let added = session
            .add_torrent(AddTorrent::from_url(link), Some(options))
            .await;
        let Ok(AddTorrentResponse::ListOnly(listed)) = added else {
            panic!("not listed");
        };
        let made = torrent_from_bytes(&listed.torrent_bytes).expect("torrent");
        assert_eq!(made.url_list, ["http://web.example/a b/"]);
        assert_eq!(made.info_hash.as_string(), torrent.info_hash);
        session.stop().await;
    })
    .await;
}

/// Storage that takes no data.
#[derive(Clone, Copy)]
enum BrokenStorage {
    DiskFull,
    Panics,
}

impl StorageFactory for BrokenStorage {
    type Storage = Self;

    fn create(&self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<Self> {
        Ok(*self)
    }

    fn clone_box(&self) -> BoxStorageFactory {
        self.boxed()
    }
}

impl TorrentStorage for BrokenStorage {
    fn init(&mut self, _: &ManagedTorrentShared, _: &TorrentMetadata) -> anyhow::Result<()> {
        Ok(())
    }

    fn pread_exact(&self, _: usize, _: u64, buffer: &mut [u8]) -> anyhow::Result<()> {
        buffer.fill(0);
        Ok(())
    }

    fn pwrite_all(&self, _: usize, _: u64, _: &[u8]) -> anyhow::Result<()> {
        match self {
            Self::DiskFull => Err(io::Error::from_raw_os_error(112).into()),
            Self::Panics => panic!("a test's storage"),
        }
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

/// The error that a download into this storage ends with.
async fn error_with(storage: BrokenStorage, torrent: &Torrent, peers: Vec<SocketAddr>) -> String {
    let session = guarded_session(ANY, None).await;
    let options = AddTorrentOptions {
        storage_factory: Some(storage.boxed()),
        output_folder: Some("unused".to_owned()),
        initial_peers: Some(peers),
        ..Default::default()
    };
    let handle = added(&session, torrent, options).await;
    let error = loop {
        if let Some(error) = handle.stats().error {
            break error;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    session.stop().await;
    error
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_write_or_a_panic_stops_a_web_seed_download_like_one_from_a_peer() {
    bounded(async {
        let home = Home::new();
        let server = home.web_server(Answers::Exact);
        let from_peer = home.torrent("Broken", &[("a.srt", "content")]).await;
        let (_peer, address) = peer(&[&from_peer], None).await;
        let from_web = Torrent {
            bytes: from_peer.bytes.clone(),
            info_hash: from_peer.info_hash.clone(),
            folder: from_peer.folder.clone(),
        };
        let from_web = from_web.with_web_seed(&server.url());

        let expected = error_with(BrokenStorage::DiskFull, &from_peer, vec![address]).await;
        assert!(is_disk_full(&expected), "{expected}");
        let error = error_with(BrokenStorage::DiskFull, &from_web, vec![]).await;
        assert_eq!(error, expected);

        let error = error_with(BrokenStorage::Panics, &from_web, vec![]).await;
        assert!(error.contains("panic while downloading"), "{error}");
    })
    .await;
}
