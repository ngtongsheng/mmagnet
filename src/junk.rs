//! Files of a torrent that hardly anybody wants: samples, site promos, links and read-me files. They
//! start unticked. The rules read names and sizes only, and the gate knows nothing of them.

use serde::Serialize;

use crate::worker::ipc::PreviewFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Sample,
    Promo,
    Link,
    Info,
    ReadMe,
    TinyVideo,
}

impl Reason {
    /// What follows "likely junk" where people read it.
    pub fn words(self) -> &'static str {
        match self {
            Self::Sample => "sample",
            Self::Promo => "promo",
            Self::Link => "web link",
            Self::Info => "info file",
            Self::ReadMe => "read-me",
            Self::TinyVideo => "tiny video",
        }
    }
}

const SUBTITLES: [&str; 6] = ["srt", "ass", "ssa", "sub", "idx", "vtt"];
const VIDEOS: [&str; 13] = [
    "mkv", "mp4", "m4v", "avi", "mov", "wmv", "webm", "mpg", "mpeg", "ts", "m2ts", "flv", "ogv",
];
const LINKS: [&str; 3] = ["url", "webloc", "lnk"];
/// The empty one is a name without an extension.
const TEXTS: [&str; 4] = ["txt", "md", "rtf", ""];
/// No ending that is also a common word of a title, like "me" or "in": "Follow.Me" is no site.
const HOST_ENDINGS: [&str; 11] = [
    "com", "net", "org", "info", "biz", "to", "tv", "cc", "ws", "xyz", "io",
];
const TINY_BYTES: u64 = 100 << 20;

/// One entry for each file, in the same order. No allowlisted file is marked if all of them would be.
pub fn reasons(files: &[PreviewFile]) -> Vec<Option<Reason>> {
    let largest = files.iter().map(|file| file.size).max().unwrap_or(0);
    let videos = files.iter().filter(|file| {
        let name = file.path.last();
        name.is_some_and(|name| VIDEOS.contains(&split(name).1.as_str()))
    });
    let largest_video = videos.map(|file| file.size).max().unwrap_or(0);
    let mut reasons: Vec<_> = files
        .iter()
        .map(|file| reason(file, largest, largest_video))
        .collect();
    let mut allowlisted = files.iter().zip(&reasons).filter(|(f, _)| f.allowlisted);
    if allowlisted.all(|(_, reason)| reason.is_some()) {
        for (file, reason) in files.iter().zip(&mut reasons) {
            if file.allowlisted {
                *reason = None;
            }
        }
    }
    reasons
}

/// A name without its extension, and the extension in lower case.
fn split(name: &str) -> (&str, String) {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    (stem, extension.to_ascii_lowercase())
}

fn reason(file: &PreviewFile, largest: u64, largest_video: u64) -> Option<Reason> {
    let (name, folders) = file.path.split_last()?;
    let (stem, extension) = split(name);
    let extension = extension.as_str();
    let video = VIDEOS.contains(&extension);
    let sample_folder = |folder: &String| {
        folder.eq_ignore_ascii_case("sample") || folder.eq_ignore_ascii_case("samples")
    };
    if SUBTITLES.contains(&extension) {
        None
    } else if LINKS.contains(&extension) {
        Some(Reason::Link)
    } else if extension == "nfo" {
        Some(Reason::Info)
    } else if TEXTS.contains(&extension) && is_read_me(stem) {
        Some(Reason::ReadMe)
    } else if video
        && file.size < largest_video
        && (words(stem).any(|word| word == "sample") || folders.iter().any(sample_folder))
    {
        Some(Reason::Sample)
    } else if file.size < largest && is_host(stem) {
        Some(Reason::Promo)
    } else if video && file.size < TINY_BYTES && file.size.saturating_mul(20) < largest_video {
        Some(Reason::TinyVideo)
    } else {
        None
    }
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

fn is_read_me(stem: &str) -> bool {
    let words: Vec<String> = words(stem).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    matches!(
        words.as_slice(),
        ["readme"] | ["read", "me"] | ["downloaded", "from", ..] | ["torrent", "downloaded", ..]
    )
}

/// Whether the name is nothing but a site's address, in brackets or not.
fn is_host(stem: &str) -> bool {
    let host = stem.trim_matches(|c| "[](){} ".contains(c));
    let label =
        |label: &str| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-');
    host.rsplit_once('.').is_some_and(|(name, ending)| {
        name.split('.').all(label) && HOST_ENDINGS.iter().any(|e| e.eq_ignore_ascii_case(ending))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    fn file(path: &str, mib: u64) -> PreviewFile {
        PreviewFile {
            index: 0,
            path: path.split('/').map(str::to_owned).collect(),
            size: mib * MIB,
            allowlisted: true,
        }
    }

    /// The reason for one file beside a film of 4 GiB.
    fn beside_a_film(path: &str, mib: u64) -> Option<Reason> {
        reasons(&[file("Film.mkv", 4096), file(path, mib)])[1]
    }

    #[test]
    fn each_rule_marks_its_files() {
        use Reason::{Info, Link, Promo, ReadMe, Sample, TinyVideo};

        let cases = [
            ("film-sample.mkv", 300, Sample),
            ("Sample/clip.mp4", 300, Sample),
            ("SAMPLES/clip.avi", 300, Sample),
            ("www.site.com.mp4", 300, Promo),
            ("[site.to].jpg", 1, Promo),
            ("Site.url", 0, Link),
            ("Site.webloc", 0, Link),
            ("Site.LNK", 0, Link),
            ("Film.NFO", 0, Info),
            ("README.txt", 0, ReadMe),
            ("Read Me.md", 0, ReadMe),
            ("Downloaded from site.com.txt", 0, ReadMe),
            ("Torrent_downloaded_from_here.txt", 0, ReadMe),
            ("intro.mp4", 99, TinyVideo),
        ];
        for (path, mib, expected) in cases {
            assert_eq!(beside_a_film(path, mib), Some(expected), "{path}");
        }
    }

    #[test]
    fn near_misses_are_not_marked() {
        let cases = [
            ("The Sampler.mp4", 300),
            ("Samplers/clip.mp4", 300),
            ("Extras/making-of.mp4", 200),
            ("extra.mp4", 250),
            ("Follow.Me.mkv", 300),
            ("see www.site.com.mp4", 300),
            ("readme first.txt", 0),
            ("readme.exe", 0),
            ("notes.txt", 0),
            ("Film.sample.srt", 0),
            ("www.site.com.srt", 0),
            ("sample.wav", 1),
        ];
        for (path, mib) in cases {
            assert_eq!(beside_a_film(path, mib), None, "{path}");
        }
    }

    #[test]
    fn sizes_and_the_other_files_decide() {
        let marked = |files: &[PreviewFile]| reasons(files).iter().flatten().count();

        assert_eq!(marked(&[file("Free Sample.mkv", 700)]), 0);
        assert_eq!(
            marked(&[file("Samples/kick.wav", 1), file("Samples/snare.wav", 2)]),
            0
        );
        assert_eq!(
            marked(&[file("Show.E01.mkv", 40), file("Show.E02.mkv", 40)]),
            0
        );
        assert_eq!(
            marked(&[file("www.site.com.mkv", 700), file("poster.jpg", 1)]),
            0
        );
        assert_eq!(marked(&[file("a.url", 0), file("b.nfo", 0)]), 0);
    }

    #[test]
    fn a_file_that_will_be_held_is_marked_beside_junk_that_is_all_there_is() {
        let held = PreviewFile {
            allowlisted: false,
            ..file("Site.url", 0)
        };

        assert_eq!(
            reasons(&[file("Film.nfo", 0), held]),
            [None, Some(Reason::Link)]
        );
    }
}
