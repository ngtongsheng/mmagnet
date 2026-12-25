//! The `.torrent` files that an add dialog offers: those in a folder that are not in the queue.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::worker::info_hash;
use crate::worker::ipc::Source;

/// The `.torrent` files directly in the folder, newest first, without those whose info hash is in
/// `queued`. Empty if the folder cannot be read.
pub fn scan(folder: &Path, queued: &HashSet<&str>) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let extension = path.extension();
            extension.is_some_and(|extension| extension.eq_ignore_ascii_case("torrent"))
        })
        .filter_map(|path| {
            let metadata = fs::metadata(&path).ok().filter(fs::Metadata::is_file)?;
            Some((Reverse(metadata.modified().ok()?), path))
        })
        .filter(|(_, path)| !is_queued(path, queued))
        .collect();
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// A file that cannot be read or parsed counts as not queued: opening it says what is wrong.
fn is_queued(path: &Path, queued: &HashSet<&str>) -> bool {
    let Ok(Source::Torrent(torrent)) = Source::read(path) else {
        return false;
    };
    info_hash(&torrent).is_ok_and(|hash| queued.contains(hash.as_str()))
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::{Duration, SystemTime};

    use tempfile::TempDir;

    use super::*;

    /// A temp folder with these files and contents, each newer than the one before.
    fn folder(files: &[(&str, &str)]) -> TempDir {
        let folder = tempfile::tempdir().expect("temp dir");
        for (age, (name, content)) in files.iter().rev().enumerate() {
            let path = folder.path().join(name);
            fs::write(&path, content).expect("file");
            let age = Duration::from_secs(60 * (age as u64 + 1));
            let file = File::options().write(true).open(path).expect("open");
            file.set_modified(SystemTime::now() - age).expect("time");
        }
        folder
    }

    /// The text of a .torrent file with one file of this one-letter name.
    fn torrent(name: char) -> String {
        format!(
            "d4:infod6:lengthi1e4:name1:{name}12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee"
        )
    }

    fn names(found: &[PathBuf]) -> Vec<String> {
        let name = |path: &PathBuf| Some(path.file_name()?.to_string_lossy().into_owned());
        found.iter().filter_map(name).collect()
    }

    #[test]
    fn only_torrent_files_of_the_folder_itself_newest_first() {
        let downloads = folder(&[
            ("old.torrent", ""),
            ("note.txt", ""),
            ("Loud.TORRENT", ""),
            ("torrent", ""),
            ("a.torrent", ""),
        ]);
        let inner = downloads.path().join("folder.torrent");
        fs::create_dir(&inner).expect("folder");
        fs::write(inner.join("inner.torrent"), "x").expect("file");
        assert_eq!(
            names(&scan(downloads.path(), &HashSet::new())),
            ["a.torrent", "Loud.TORRENT", "old.torrent"]
        );
    }

    #[test]
    fn a_torrent_of_the_queue_is_left_out_whatever_its_file_is_called() {
        let (queued, other) = (torrent('a'), torrent('b'));
        let downloads = folder(&[
            ("broken.torrent", "not a torrent"),
            ("renamed copy.torrent", &queued),
            ("other.torrent", &other),
            ("queued.torrent", &queued),
        ]);
        let hash = info_hash(queued.as_bytes()).expect("torrent");
        assert_eq!(
            names(&scan(downloads.path(), &HashSet::from([hash.as_str()]))),
            ["other.torrent", "broken.torrent"]
        );
    }

    #[test]
    fn a_missing_folder_or_a_file_gives_nothing() {
        let downloads = folder(&[("a.torrent", "")]);
        let nothing = HashSet::new();
        assert!(scan(&downloads.path().join("gone"), &nothing).is_empty());
        assert!(scan(&downloads.path().join("a.torrent"), &nothing).is_empty());
    }
}
