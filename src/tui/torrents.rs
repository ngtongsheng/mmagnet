//! Finds the `.torrent` files that the add dialog offers.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

/// The `.torrent` files directly in the folder, newest first. Empty if the folder cannot be read.
pub fn scan(folder: &Path) -> Vec<PathBuf> {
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
        .collect();
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::folder;
    use super::*;

    fn names(found: &[PathBuf]) -> Vec<String> {
        let name = |path: &PathBuf| Some(path.file_name()?.to_string_lossy().into_owned());
        found.iter().filter_map(name).collect()
    }

    #[test]
    fn only_torrent_files_of_the_folder_itself_newest_first() {
        let downloads = folder(&[
            "old.torrent",
            "note.txt",
            "Loud.TORRENT",
            "torrent",
            "a.torrent",
        ]);
        let inner = downloads.path().join("folder.torrent");
        fs::create_dir(&inner).expect("folder");
        fs::write(inner.join("inner.torrent"), "x").expect("file");
        assert_eq!(
            names(&scan(downloads.path())),
            ["a.torrent", "Loud.TORRENT", "old.torrent"]
        );
    }

    #[test]
    fn a_missing_folder_or_a_file_gives_nothing() {
        let downloads = folder(&["a.torrent"]);
        assert!(scan(&downloads.path().join("gone")).is_empty());
        assert!(scan(&downloads.path().join("a.torrent")).is_empty());
    }
}
