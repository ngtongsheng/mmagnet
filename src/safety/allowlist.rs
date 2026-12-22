//! Decides which files of a safe torrent may be downloaded, by final file extension.

use super::paths::{EntryKind, SafeEntries};

/// File extensions the user accepts, compared without ASCII case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowlist(Vec<String>);

impl Allowlist {
    /// Extensions are given without the leading dot.
    pub fn new(extensions: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self(extensions.into_iter().map(Into::into).collect())
    }

    fn contains(&self, extension: &str) -> bool {
        self.0.iter().any(|e| e.eq_ignore_ascii_case(extension))
    }
}

impl Default for Allowlist {
    fn default() -> Self {
        Self::new(["mkv", "mp4", "avi", "srt", "ass"])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClass {
    Allowlisted,
    NotAllowlisted,
    /// Not allowlisted, and an earlier extension poses as an allowlisted one: `movie.mp4.exe`.
    Disguised,
}

pub fn classify(file_name: &str, allowlist: &Allowlist) -> FileClass {
    // A leading dot marks a hidden file, not an extension.
    let visible = file_name.strip_prefix('.').unwrap_or(file_name);
    let mut extensions = visible.split('.');
    let _stem = extensions.next();
    let Some(last) = extensions.next_back() else {
        return FileClass::NotAllowlisted;
    };
    if allowlist.contains(last) {
        FileClass::Allowlisted
    } else if extensions.any(|e| allowlist.contains(e.trim())) {
        FileClass::Disguised
    } else {
        FileClass::NotAllowlisted
    }
}

/// Indices into the torrent's file list to download when the user picks nothing.
pub fn default_selection(safe: SafeEntries<'_>, allowlist: &Allowlist) -> Vec<usize> {
    safe.entries()
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.kind == EntryKind::File)
        .filter(|(_, entry)| {
            entry
                .path
                .last()
                .is_some_and(|name| classify(name, allowlist) == FileClass::Allowlisted)
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::paths::{TorrentEntry, check_paths};

    #[test]
    fn files_are_classified_by_final_extension() {
        use FileClass::*;
        let cases = [
            ("movie.mkv", Allowlisted),
            ("movie.MP4", Allowlisted),
            ("movie.Avi", Allowlisted),
            ("movie.en.srt", Allowlisted),
            ("movie.ass", Allowlisted),
            ("movie.2024.1080p.mkv", Allowlisted),
            ("映画.mkv", Allowlisted),
            ("setup.exe.mkv", Allowlisted),
            ("setup.exe", NotAllowlisted),
            ("movie.2024.exe", NotAllowlisted),
            ("mkv", NotAllowlisted),
            (".mkv", NotAllowlisted),
            ("mp4.exe", NotAllowlisted),
            // Kelvin sign, which Unicode lowercases to "k".
            ("movie.m\u{212A}v", NotAllowlisted),
            ("movie.mkv\u{200B}", NotAllowlisted),
            ("movie.mp4.exe", Disguised),
            ("movie.MP4.scr", Disguised),
            ("movie.mp4      .exe", Disguised),
            ("movie.mp4.part1.exe", Disguised),
        ];
        for (name, expected) in cases {
            assert_eq!(classify(name, &Allowlist::default()), expected, "{name:?}");
        }
    }

    #[test]
    fn a_custom_allowlist_replaces_the_default() {
        let allowlist = Allowlist::new(["FLAC"]);
        assert_eq!(classify("song.flac", &allowlist), FileClass::Allowlisted);
        assert_eq!(classify("movie.mkv", &allowlist), FileClass::NotAllowlisted);
    }

    #[test]
    fn default_selection_keeps_allowlisted_files_only() {
        let entries = [
            ("readme.txt", EntryKind::File),
            ("movie.mkv", EntryKind::File),
            ("pad.mkv", EntryKind::Padding),
            ("movie.mp4.exe", EntryKind::File),
            ("movie.srt", EntryKind::File),
        ]
        .map(|(name, kind)| TorrentEntry {
            path: vec!["dir".to_owned(), name.to_owned()],
            kind,
        });
        let safe = check_paths("ok", &entries).expect("safe torrent");
        assert_eq!(default_selection(safe, &Allowlist::default()), [1, 4]);
    }
}
