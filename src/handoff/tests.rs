use std::path::PathBuf;

use super::*;

pub const INFO_HASH: &str = "0123456789abcdef0123456789abcdef01234567";
const ID: &str = "0a1b2c3d";

/// Writes the files, given as `/`-separated paths with their content, and describes them. The
/// manifest itself is not written yet.
pub fn download(quarantine_dir: &Path, id: &str, name: &str, files: &[(&str, &str)]) -> Handoff {
    let folder = quarantine_dir.join(id).join("files");
    let files = files
        .iter()
        .map(|(path, content)| {
            let target = folder.join(path);
            fs::create_dir_all(target.parent().expect("parent")).expect("create dir");
            fs::write(target, content).expect("write");
            HandoffFile {
                path: path.split('/').map(str::to_owned).collect(),
                size: content.len() as u64,
            }
        })
        .collect();
    Handoff {
        version: VERSION,
        job_id: id.to_owned(),
        torrent_name: name.to_owned(),
        info_hash: INFO_HASH.to_owned(),
        files,
    }
}

/// Writes a manifest without any check, as a hostile or broken writer would.
pub fn tamper(quarantine_dir: &Path, id: &str, handoff: &Handoff) {
    let manifest = serde_json::to_vec(handoff).expect("encode");
    fs::write(quarantine_dir.join(id).join(MANIFEST), manifest).expect("write");
}

/// Links a folder in a way that needs no special rights.
pub fn link_folder(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("symlink");
    #[cfg(windows)]
    {
        // cmd reads `/` as an option, so the paths must use backslashes only.
        let native = |path: &Path| path.iter().collect::<PathBuf>();
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([native(link), native(target)])
            .stdout(std::process::Stdio::null())
            .status()
            .expect("run mklink");
        assert!(status.success());
    }
}

struct Quarantine(tempfile::TempDir);

impl Quarantine {
    fn new() -> (Self, Handoff) {
        let root = tempfile::tempdir().expect("temp dir");
        let handoff = download(
            root.path(),
            ID,
            "Show",
            &[("a.srt", "one"), ("s/b.srt", "2")],
        );
        (Self(root), handoff)
    }

    fn job_dir(&self) -> PathBuf {
        self.0.path().join(ID)
    }

    fn read(&self) -> Result<Option<Handoff>, HandoffError> {
        read_ready(&self.job_dir())
    }

    fn rejection(&self) -> String {
        match self.read() {
            Err(HandoffError::Rejected(problem)) => problem,
            other => panic!("not rejected: {other:?}"),
        }
    }
}

#[test]
fn a_job_is_ready_once_its_manifest_is_written() {
    let (quarantine, handoff) = Quarantine::new();
    assert_eq!(quarantine.read().expect("read"), None);
    // What a writer that crashed before the rename leaves behind.
    fs::write(quarantine.job_dir().join("handoff.tmp"), "{").expect("write");
    assert_eq!(quarantine.read().expect("read"), None);
    write(quarantine.0.path(), &handoff).expect("written");
    assert_eq!(quarantine.read().expect("read"), Some(handoff));
}

#[test]
fn the_format_matches_its_documentation() {
    let documented = r#"{
        "version": 1,
        "job_id": "0a1b2c3d",
        "torrent_name": "Show",
        "info_hash": "0123456789abcdef0123456789abcdef01234567",
        "files": [{ "path": ["a.srt"], "size": 3 }, { "path": ["s", "b.srt"], "size": 1 }]
    }"#;
    let (quarantine, handoff) = Quarantine::new();
    fs::write(quarantine.job_dir().join(MANIFEST), documented).expect("write");
    assert_eq!(quarantine.read().expect("read"), Some(handoff));
}

#[test]
fn a_manifest_that_breaks_a_rule_is_neither_written_nor_accepted() {
    type Tamper = fn(&mut Handoff);
    let cases: [(Tamper, &str); 12] = [
        (|h| h.version = 2, "version 2"),
        (|h| h.job_id = "ffffffff".to_owned(), "another job id"),
        (|h| h.info_hash = "../x".to_owned(), "info hash"),
        (|h| h.files.clear(), "no files"),
        (|h| h.torrent_name = "..".to_owned(), "unsafe path"),
        (|h| h.torrent_name = "a/b".to_owned(), "unsafe path"),
        (
            |h| h.files[0].path = vec!["..".to_owned(), "a".to_owned()],
            "unsafe path",
        ),
        (|h| h.files[0].path = vec!["C:".to_owned()], "unsafe path"),
        (|h| h.files[1] = h.files[0].clone(), "unsafe path"),
        (|h| h.files[0].size += 1, "3 bytes, the manifest says 4"),
        (|h| h.files[0].path = vec!["gone.srt".to_owned()], "missing"),
        (|h| h.files[0].path = vec!["s".to_owned()], "unsafe path"),
    ];
    for (change, expected) in cases {
        let (quarantine, mut handoff) = Quarantine::new();
        change(&mut handoff);
        assert!(write(quarantine.0.path(), &handoff).is_err(), "{expected}");
        assert_eq!(quarantine.read().expect("nothing written"), None);
        tamper(quarantine.0.path(), ID, &handoff);
        let problem = quarantine.rejection();
        assert!(problem.contains(expected), "{expected}: {problem}");
    }
}

#[test]
fn damaged_and_huge_manifests_are_rejected() {
    let (quarantine, handoff) = Quarantine::new();
    let manifest = quarantine.job_dir().join(MANIFEST);
    for content in ["", "{", "[]", r#"{"version":1}"#, r#"{"version":"1"}"#] {
        fs::write(&manifest, content).expect("write");
        assert!(quarantine.rejection().contains("not valid"), "{content}");
    }
    let mut padded = serde_json::to_vec(&handoff).expect("encode");
    padded.resize(MAX_MANIFEST_BYTES as usize, b' ');
    fs::write(&manifest, &padded).expect("write");
    assert_eq!(quarantine.read().expect("read"), Some(handoff));
    padded.push(b' ');
    fs::write(&manifest, &padded).expect("write");
    assert!(quarantine.rejection().contains("larger than"));

    fs::remove_file(&manifest).expect("remove");
    fs::create_dir(&manifest).expect("create dir");
    assert!(quarantine.rejection().contains("not a regular file"));
}

#[test]
fn links_anywhere_in_a_job_are_rejected() {
    let (quarantine, handoff) = Quarantine::new();
    tamper(quarantine.0.path(), ID, &handoff);
    let elsewhere = tempfile::tempdir().expect("temp dir");
    for (index, inside) in ["files/s", "files", ""].into_iter().enumerate() {
        let original = quarantine.job_dir().join(inside);
        let original: PathBuf = original.components().collect();
        let moved = elsewhere.path().join(index.to_string());
        fs::rename(&original, &moved).expect("rename");
        link_folder(&original, &moved);
        let problem = quarantine.rejection();
        assert!(problem.contains("link"), "{inside:?}: {problem}");
    }
}

#[test]
fn only_a_folder_named_like_a_job_can_be_one() {
    let (quarantine, handoff) = Quarantine::new();
    tamper(quarantine.0.path(), ID, &handoff);
    let other = quarantine.0.path().join("0A1B2C3D-copy");
    fs::rename(quarantine.job_dir(), &other).expect("rename");
    assert!(matches!(
        read_ready(&other),
        Err(HandoffError::NotAJobFolder)
    ));
    let file = quarantine.0.path().join("ffffffff");
    fs::write(&file, "").expect("write");
    assert!(matches!(read_ready(&file), Ok(None)));
}
