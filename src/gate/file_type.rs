//! Checks that a file's content is what its extension claims.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use magika::TypeInfo;

/// UTF-8 byte order mark plus `[Script Info]`, the longest header compared.
const HEADER_LEN: u64 = 16;

#[derive(Debug)]
pub enum TypeCheckError {
    Unreadable(io::Error),
    /// Says what the content looks like instead.
    Mismatch(String),
}

pub struct TypeChecker(magika::Session);

impl TypeChecker {
    pub fn new() -> magika::Result<Self> {
        magika::Session::new().map(Self)
    }

    pub fn check(&mut self, path: &Path, extension: &str) -> Result<(), TypeCheckError> {
        let mut file = File::open(path).map_err(TypeCheckError::Unreadable)?;
        let mut header = Vec::new();
        file.by_ref()
            .take(HEADER_LEN)
            .read_to_end(&mut header)
            .map_err(TypeCheckError::Unreadable)?;
        let identified = self
            .0
            .identify_content_sync(file)
            .map_err(|e| TypeCheckError::Mismatch(format!("content not identified: {e}")))?;
        if matches_extension(identified.info(), &header, extension) {
            Ok(())
        } else {
            Err(TypeCheckError::Mismatch(format!(
                "content looks like {}, not {extension}",
                identified.info().label
            )))
        }
    }
}

impl fmt::Debug for TypeChecker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TypeChecker")
    }
}

/// Magika has no label for avi or ass (docs/findings.md). For those two, its nearest label must fit
/// and the file must start with the format's own header.
fn matches_extension(content: &TypeInfo, header: &[u8], extension: &str) -> bool {
    match extension.to_ascii_lowercase().as_str() {
        // Magika falls back to unknown, or txt for text, when it is unsure.
        "avi" => matches!(content.label, "wav" | "unknown") && is_avi_header(header),
        "ass" => matches!(content.label, "csv" | "txt") && is_ass_header(header),
        extension => content.extensions.contains(&extension),
    }
}

fn is_avi_header(header: &[u8]) -> bool {
    header.starts_with(b"RIFF") && header.get(8..12) == Some(b"AVI ")
}

fn is_ass_header(header: &[u8]) -> bool {
    header
        .strip_prefix(b"\xEF\xBB\xBF")
        .unwrap_or(header)
        .starts_with(b"[Script Info]")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\n00:00:01,000 --> 00:00:04,000\nHello there.\n\n\
                       2\n00:00:05,000 --> 00:00:08,000\nGeneral greeting.\n";
    const ASS: &str = "[Script Info]\nTitle: Demo\nScriptType: v4.00+\n\n[Events]\n\
        Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
        Dialogue: 0,0:00:01.00,0:00:04.00,Default,,0,0,0,,Hello there.\n\
        Dialogue: 0,0:00:05.00,0:00:08.00,Default,,0,0,0,,General greeting.\n";

    fn passes(content: impl AsRef<[u8]>, extension: &str) -> bool {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("sample");
        std::fs::write(&path, content).expect("write");
        let mut checker = TypeChecker::new().expect("magika session");
        match checker.check(&path, extension) {
            Ok(()) => true,
            Err(TypeCheckError::Mismatch(_)) => false,
            Err(TypeCheckError::Unreadable(e)) => panic!("unreadable: {e}"),
        }
    }

    #[test]
    fn subtitles_pass_under_their_own_extension_only() {
        assert!(passes(SRT, "srt"));
        assert!(passes(SRT, "SRT"));
        assert!(passes(ASS, "ass"));
        assert!(passes(format!("\u{FEFF}{ASS}"), "ass"));
        assert!(!passes(SRT, "ass"));
        assert!(!passes(ASS, "srt"));
        assert!(!passes(SRT, "mkv"));
    }

    #[test]
    fn scripts_and_empty_files_do_not_pass() {
        for extension in ["mkv", "mp4", "avi", "srt", "ass"] {
            assert!(!passes("#!/bin/sh\necho hello\n", extension), "{extension}");
            assert!(!passes("", extension), "{extension}");
        }
    }

    #[test]
    fn avi_needs_the_label_and_the_container_header() {
        let label = |label| TypeInfo {
            label,
            mime_type: "",
            group: "",
            description: "",
            extensions: &[],
            is_text: false,
        };
        let avi = b"RIFF\x24\x00\x00\x00AVI LIST";
        assert!(matches_extension(&label("wav"), avi, "avi"));
        assert!(matches_extension(&label("unknown"), avi, "avi"));
        assert!(!matches_extension(&label("unknown"), b"MZ", "avi"));
        assert!(!matches_extension(&label("pebin"), avi, "avi"));
        for header in [&b"RIFF\x24\x00\x00\x00WAVEfmt "[..], b"RIFF", b""] {
            assert!(!matches_extension(&label("wav"), header, "avi"));
        }
    }
}
