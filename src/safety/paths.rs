//! Rejects torrents whose names could escape the download folder, alias another file or mislead the user.
//!
//! Windows rules apply on every OS, because a Linux download may land on NTFS.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;

/// Longest file name NTFS stores, in UTF-16 units.
const MAX_COMPONENT_UTF16: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    /// BEP 47 padding (attr `p`). librqbit never writes these, and equal lengths share one path.
    Padding,
    /// The entry has attr `l` or carries a symlink path. Takes precedence over padding.
    Symlink,
}

/// One entry of a torrent's file list, with path components decoded the way librqbit writes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentEntry {
    pub path: Vec<String>,
    pub kind: EntryKind,
}

/// A file list in which every path passed [`check_paths`]. Keeps the torrent's file order.
#[derive(Debug, Clone, Copy)]
pub struct SafeEntries<'a>(&'a [TorrentEntry]);

impl<'a> SafeEntries<'a> {
    pub fn entries(&self) -> &'a [TorrentEntry] {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsafeReason {
    Empty,
    DotComponent,
    Absolute,
    DriveLetter,
    Separator,
    AlternateStream,
    InvalidChar(char),
    ControlChar(char),
    BidiControl(char),
    TrailingDotOrSpace,
    ReservedDeviceName,
    TooLong,
    Symlink,
    DuplicatePath,
    FileDirectoryCollision,
}

impl fmt::Display for UnsafeReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty name"),
            Self::DotComponent => f.write_str("'.' or '..' as a name"),
            Self::Absolute => f.write_str("absolute or network path"),
            Self::DriveLetter => f.write_str("drive letter"),
            Self::Separator => f.write_str("path separator inside a name"),
            Self::AlternateStream => f.write_str("':' (alternate data stream)"),
            Self::InvalidChar(c) => write!(f, "character {c:?} is not valid on Windows"),
            Self::ControlChar(c) => write!(f, "control character U+{:04X}", u32::from(*c)),
            Self::BidiControl(c) => {
                write!(f, "text direction character U+{:04X}", u32::from(*c))
            }
            Self::TrailingDotOrSpace => f.write_str("name ends with a dot or space"),
            Self::ReservedDeviceName => f.write_str("reserved Windows device name"),
            Self::TooLong => write!(f, "name longer than {MAX_COMPONENT_UTF16} UTF-16 units"),
            Self::Symlink => f.write_str("symbolic link"),
            Self::DuplicatePath => f.write_str("same path as another file, ignoring case"),
            Self::FileDirectoryCollision => f.write_str("same path used as file and directory"),
        }
    }
}

/// Why a whole torrent was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    /// The offending torrent name or file path, unescaped: display it through `Display` only.
    pub path: Vec<String>,
    pub reason: UnsafeReason,
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Debug formatting escapes control and bidi characters that could corrupt a terminal.
        write!(f, "unsafe path {:?}: {}", self.path.join("/"), self.reason)
    }
}

impl std::error::Error for Rejection {}

/// Accepts a torrent only if its name and every path in it are safe to create on Windows.
pub fn check_paths<'a>(
    torrent_name: &str,
    entries: &'a [TorrentEntry],
) -> Result<SafeEntries<'a>, Rejection> {
    check_component(torrent_name).map_err(|reason| Rejection {
        path: vec![torrent_name.to_owned()],
        reason,
    })?;
    let mut tree = PathTree::default();
    for entry in entries {
        check_entry(entry, &mut tree).map_err(|reason| Rejection {
            path: entry.path.clone(),
            reason,
        })?;
    }
    Ok(SafeEntries(entries))
}

fn check_entry(entry: &TorrentEntry, tree: &mut PathTree) -> Result<(), UnsafeReason> {
    if entry.kind == EntryKind::Symlink {
        return Err(UnsafeReason::Symlink);
    }
    if entry.path.is_empty() {
        return Err(UnsafeReason::Empty);
    }
    for component in &entry.path {
        check_component(component)?;
    }
    match entry.kind {
        EntryKind::Padding => Ok(()),
        EntryKind::File | EntryKind::Symlink => tree.insert(&entry.path),
    }
}

fn check_component(name: &str) -> Result<(), UnsafeReason> {
    if name.is_empty() {
        return Err(UnsafeReason::Empty);
    }
    if name == "." || name == ".." {
        return Err(UnsafeReason::DotComponent);
    }
    if name.starts_with(['/', '\\']) {
        return Err(UnsafeReason::Absolute);
    }
    if let [letter, b':', ..] = name.as_bytes()
        && letter.is_ascii_alphabetic()
    {
        return Err(UnsafeReason::DriveLetter);
    }
    for c in name.chars() {
        match c {
            '/' | '\\' => return Err(UnsafeReason::Separator),
            ':' => return Err(UnsafeReason::AlternateStream),
            '<' | '>' | '"' | '|' | '?' | '*' => return Err(UnsafeReason::InvalidChar(c)),
            '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}' => return Err(UnsafeReason::BidiControl(c)),
            c if c.is_control() => return Err(UnsafeReason::ControlChar(c)),
            _ => {}
        }
    }
    if name.ends_with(['.', ' ']) {
        return Err(UnsafeReason::TrailingDotOrSpace);
    }
    if is_reserved_device_name(name) {
        return Err(UnsafeReason::ReservedDeviceName);
    }
    if name.encode_utf16().count() > MAX_COMPONENT_UTF16 {
        return Err(UnsafeReason::TooLong);
    }
    Ok(())
}

fn is_reserved_device_name(name: &str) -> bool {
    // Windows ignores everything after the first dot, and spaces before it: "con .txt" is CON.
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    stem.strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|port| {
            let mut chars = port.chars();
            matches!(chars.next(), Some('1'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Node {
    File,
    Directory(usize),
}

/// Case-insensitive tree of the paths seen so far. Keyed by parent id, not by joined prefix, so a
/// hostile path with a huge number of components costs linear memory.
#[derive(Default)]
struct PathTree {
    nodes: HashMap<(usize, String), Node>,
}

impl PathTree {
    fn insert(&mut self, path: &[String]) -> Result<(), UnsafeReason> {
        let mut parent = 0;
        for (depth, component) in path.iter().enumerate() {
            let is_file = depth + 1 == path.len();
            let next_id = self.nodes.len() + 1;
            match self.nodes.entry((parent, fold_case(component))) {
                Entry::Vacant(slot) => {
                    slot.insert(if is_file {
                        Node::File
                    } else {
                        Node::Directory(next_id)
                    });
                    parent = next_id;
                }
                Entry::Occupied(slot) => match *slot.get() {
                    Node::Directory(id) if !is_file => parent = id,
                    Node::File if is_file => return Err(UnsafeReason::DuplicatePath),
                    _ => return Err(UnsafeReason::FileDirectoryCollision),
                },
            }
        }
        Ok(())
    }
}

/// Folds slightly more than NTFS does ("ß" equals "SS"): a false match only refuses a torrent.
fn fold_case(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &[&str], kind: EntryKind) -> TorrentEntry {
        TorrentEntry {
            path: path.iter().map(|c| (*c).to_owned()).collect(),
            kind,
        }
    }

    fn files(paths: &[&[&str]]) -> Vec<TorrentEntry> {
        paths.iter().map(|p| entry(p, EntryKind::File)).collect()
    }

    fn reason(name: &str, entries: &[TorrentEntry]) -> Option<UnsafeReason> {
        check_paths(name, entries).err().map(|r| r.reason)
    }

    #[test]
    fn unsafe_components_are_rejected_in_every_position() {
        use UnsafeReason::*;
        let too_long = "a".repeat(256);
        // 128 astral characters: 256 UTF-16 units, though only 128 chars.
        let too_long_astral = "\u{20000}".repeat(128);
        let cases = [
            ("", Empty),
            (".", DotComponent),
            ("..", DotComponent),
            ("/etc", Absolute),
            ("\\Windows", Absolute),
            ("\\\\server\\share", Absolute),
            ("//server/share", Absolute),
            ("C:", DriveLetter),
            ("c:\\x.mkv", DriveLetter),
            ("C:x.mkv", DriveLetter),
            ("a/b", Separator),
            ("a\\b", Separator),
            ("..\\b", Separator),
            ("movie.mkv:evil.exe", AlternateStream),
            ("movie::$DATA", AlternateStream),
            ("a<b", InvalidChar('<')),
            ("a>b", InvalidChar('>')),
            ("a\"b", InvalidChar('"')),
            ("a|b", InvalidChar('|')),
            ("a?b", InvalidChar('?')),
            ("a*b", InvalidChar('*')),
            ("a\0b", ControlChar('\0')),
            ("a\nb", ControlChar('\n')),
            ("a\u{1b}[2Jb", ControlChar('\u{1b}')),
            ("a\u{7f}b", ControlChar('\u{7f}')),
            ("a\u{9b}b", ControlChar('\u{9b}')),
            ("name.", TrailingDotOrSpace),
            ("name ", TrailingDotOrSpace),
            ("...", TrailingDotOrSpace),
            (too_long.as_str(), TooLong),
            (too_long_astral.as_str(), TooLong),
        ];
        for (bad, expected) in cases {
            assert_eq!(reason(bad, &[]), Some(expected), "name {bad:?}");
            for path in [&[bad, "a.mkv"][..], &["dir", bad]] {
                assert_eq!(
                    reason("ok", &files(&[path])),
                    Some(expected),
                    "path {path:?}"
                );
            }
        }
    }

    #[test]
    fn bidi_controls_are_rejected() {
        let all = ['\u{061C}', '\u{200E}', '\u{200F}']
            .into_iter()
            .chain('\u{202A}'..='\u{202E}')
            .chain('\u{2066}'..='\u{2069}');
        for c in all {
            assert_eq!(
                reason(&format!("movie{c}4pm.exe"), &[]),
                Some(UnsafeReason::BidiControl(c))
            );
        }
    }

    #[test]
    fn reserved_device_names_are_rejected() {
        let ports = ["COM", "LPT"].into_iter().flat_map(|prefix| {
            "123456789¹²³"
                .chars()
                .map(move |digit| format!("{prefix}{digit}"))
        });
        let names = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
            .into_iter()
            .map(str::to_owned)
            .chain(ports);
        for name in names {
            for variant in [
                name.clone(),
                name.to_lowercase(),
                format!("{name}.mkv"),
                format!("{name}.tar.gz"),
                format!("{name} .mkv"),
            ] {
                assert_eq!(
                    reason(&variant, &[]),
                    Some(UnsafeReason::ReservedDeviceName),
                    "{variant:?}"
                );
            }
        }
    }

    #[test]
    fn conflicting_paths_are_rejected() {
        use UnsafeReason::*;
        let cases: [(&[&[&str]], UnsafeReason); 6] = [
            (&[&["a.mkv"], &["a.mkv"]], DuplicatePath),
            (&[&["Dir", "A.mkv"], &["dir", "a.MKV"]], DuplicatePath),
            (&[&["ÉTÉ.mkv"], &["été.mkv"]], DuplicatePath),
            (&[&["a"], &["a", "b.mkv"]], FileDirectoryCollision),
            (&[&["a", "b.mkv"], &["A"]], FileDirectoryCollision),
            (
                &[&["x", "a", "b", "c.mkv"], &["x", "a"]],
                FileDirectoryCollision,
            ),
        ];
        for (paths, expected) in cases {
            assert_eq!(reason("ok", &files(paths)), Some(expected), "{paths:?}");
        }
    }

    #[test]
    fn the_same_name_in_another_folder_is_no_conflict() {
        let entries = files(&[&["extras", "a.mkv"], &["a.mkv"], &["a", "extras", "a.mkv"]]);
        assert_eq!(reason("ok", &entries), None);
    }

    #[test]
    fn symlinks_and_entries_without_a_path_are_rejected() {
        assert_eq!(
            reason("ok", &[entry(&["a.mkv"], EntryKind::Symlink)]),
            Some(UnsafeReason::Symlink)
        );
        assert_eq!(reason("ok", &files(&[&[]])), Some(UnsafeReason::Empty));
    }

    #[test]
    fn padding_may_repeat_but_must_still_be_safe() {
        let pad = entry(&[".pad", "512"], EntryKind::Padding);
        assert_eq!(reason("ok", &[pad.clone(), pad]), None);
        assert_eq!(
            reason("ok", &[entry(&["..", "512"], EntryKind::Padding)]),
            Some(UnsafeReason::DotComponent)
        );
    }

    #[test]
    fn safe_torrents_pass() {
        let longest = "映".repeat(255);
        let entries = files(&[
            &["movie.2024.1080p.mkv"],
            &["Season 1", "e01.mkv"],
            &["season 1", "e02.mkv"],
            &["other", "e01.mkv"],
            &["千と千尋の神隠し", "映画.mkv"],
            &["기생충.mp4"],
            &["عربي.srt"],
            &["Amélie 🎬.avi"],
            &[".hidden"],
            &["console.mkv"],
            &["COM10.mkv"],
            &["COM.mkv"],
            &["movie.con"],
            &[longest.as_str()],
        ]);
        let safe = check_paths("流浪地球 (2019)", &entries).expect("safe torrent");
        assert_eq!(safe.entries(), entries);
    }

    #[test]
    fn one_unsafe_path_rejects_the_torrent_with_an_escaped_reason() {
        let entries = files(&[&["good.mkv"], &["dir", "a\u{202E}\u{1b}vkm.exe"]]);
        let rejection = check_paths("ok", &entries).expect_err("unsafe torrent");
        assert_eq!(rejection.path, entries[1].path);
        let message = rejection.to_string();
        assert!(message.contains("U+202E"), "{message}");
        assert!(!message.contains(['\u{202E}', '\u{1b}']), "{message:?}");
    }
}
