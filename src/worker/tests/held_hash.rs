//! The SHA-256 of a held file.

use librqbit::torrent_from_bytes;

use super::*;
use crate::gate::HeldReason;

/// Of the three bytes `abc`.
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn file(index: usize, path: &[&str], state: FileState) -> JobFile {
    JobFile {
        index,
        path: path.iter().map(|&name| name.to_owned()).collect(),
        size: 3,
        state,
    }
}

fn held(reason: HeldReason) -> FileState {
    FileState::Held {
        reason,
        detail: "why".to_owned(),
    }
}

/// Where the files with these `/`-separated paths are in the torrent. The order in which a folder
/// lists its files differs between systems.
fn positions<const N: usize>(torrent: &Torrent, paths: [&str; N]) -> [usize; N] {
    let parsed = torrent_from_bytes(&torrent.bytes).expect("torrent");
    let info = parsed.info.data.validate().expect("valid");
    let listed: Vec<_> = info
        .iter_file_details()
        .map(|file| file.filename.to_vec().join("/"))
        .collect();
    paths.map(|path| listed.iter().position(|p| p == path).expect("file"))
}

/// A held job with a held threat, a file that left quarantine and a held file in a folder, and the
/// indexes of the three.
async fn held_job(home: &Home) -> (String, [usize; 3]) {
    let files = [("a.exe", "abc"), ("b.srt", "abc"), ("sub/c.exe", "abc")];
    let torrent = home.torrent("Show", &files).await;
    let indexes = positions(&torrent, files.map(|(path, _)| path));
    let [threat, left, in_folder] = indexes;
    let released = FileState::Released {
        path: home.config.output_dir.join("b.srt"),
    };
    let files = vec![
        file(threat, &["a.exe"], held(HeldReason::Threat)),
        file(left, &["b.srt"], released),
        file(
            in_folder,
            &["sub", "c.exe"],
            held(HeldReason::NotAllowlisted),
        ),
    ];
    let state_dir = &home.config.state_dir;
    let id = plant(state_dir, torrent.new_job(), JobState::Held, files);
    fs::create_dir_all(home.files_dir(&id).join("sub")).expect("create dir");
    for path in ["a.exe", "sub/c.exe"] {
        fs::write(home.files_dir(&id).join(path), "abc").expect("write");
    }
    (id, indexes)
}

impl Home {
    async fn hash(&self, id: &str, file: usize) -> Reply {
        let id = id.to_owned();
        self.ask(Request::HashHeld { id, file }).await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_held_file_has_a_hash_also_a_threat() {
    bounded(async {
        let home = Home::new();
        let (id, [threat, left, in_folder]) = held_job(&home).await;
        let _worker = home.start(NO_THREAT, vec![]).await;
        for index in [threat, in_folder] {
            let hash = home.hash(&id, index).await;
            assert_eq!(hash, Ok(Response::Hash(ABC.to_owned())));
        }
        let failure = home.hash(&id, left).await.expect_err("not held");
        assert_eq!(failure.kind, FailureKind::Refused);
        fs::remove_file(home.files_dir(&id).join("a.exe")).expect("remove");
        let failure = home.hash(&id, threat).await.expect_err("missing");
        assert!(failure.message.contains("cannot read"), "{failure:?}");
    })
    .await;
}

/// A junction, which unlike a symlink needs no special rights.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_link_on_the_way_to_a_held_file_is_not_followed() {
    bounded(async {
        let home = Home::new();
        let (id, [_, _, in_folder]) = held_job(&home).await;
        let elsewhere = home.root.path().join("elsewhere");
        fs::create_dir(&elsewhere).expect("create dir");
        fs::write(elsewhere.join("c.exe"), "private").expect("write");
        let link = home.files_dir(&id).join("sub");
        fs::remove_dir_all(&link).expect("remove");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&link, &elsewhere])
            .output()
            .expect("run mklink");
        assert!(made.status.success(), "{made:?}");
        let _worker = home.start(NO_THREAT, vec![]).await;
        let failure = home.hash(&id, in_folder).await.expect_err("a link");
        assert!(failure.message.contains("cannot read"), "{failure:?}");
        fs::remove_dir(&link).expect("remove junction");
    })
    .await;
}
