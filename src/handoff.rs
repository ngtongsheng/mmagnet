//! Finished downloads that another install on this PC left in the quarantine, described by a manifest.
//! The format is in docs/handoff.md. Everything in such a folder is untrusted, the manifest included.

use std::fmt;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::gate::is_reparse_point;
use crate::safety::paths::{EntryKind, TorrentEntry, check_paths};
use crate::worker::queue::{is_job_id, write_atomically};

pub const VERSION: u32 = 1;
const MANIFEST: &str = "handoff.json";
/// Enough for thousands of files. Every client is sent the whole list, so it has to stay small.
const MAX_MANIFEST_BYTES: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handoff {
    pub version: u32,
    /// Also the name of the job's folder.
    pub job_id: String,
    pub torrent_name: String,
    pub info_hash: String,
    /// The picked files only. Whatever else is in the folder never leaves it.
    pub files: Vec<HandoffFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffFile {
    /// Components below the job's `files` folder.
    pub path: Vec<String>,
    pub size: u64,
}

/// Readable in every version of the format.
#[derive(Deserialize)]
struct Versioned {
    version: u32,
}

#[derive(Debug)]
pub enum HandoffError {
    /// The job breaks a rule and never will be accepted. Names in the message are escaped.
    Rejected(String),
    /// Has a manifest, but its name cannot be a job id.
    NotAJobFolder,
    /// Says nothing about the job: reading may work later.
    Io(io::Error),
}

impl fmt::Display for HandoffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(problem) => write!(f, "handoff refused: {problem}"),
            Self::NotAJobFolder => write!(f, "has a {MANIFEST}, but its name is not a job id"),
            Self::Io(e) => write!(f, "cannot read or write the handoff: {e}"),
        }
    }
}

impl std::error::Error for HandoffError {}

impl From<io::Error> for HandoffError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn rejected(problem: impl Into<String>) -> HandoffError {
    HandoffError::Rejected(problem.into())
}

/// Declares a complete job ready. The caller must not touch its folder afterwards.
pub fn write(quarantine_dir: &Path, handoff: &Handoff) -> Result<(), HandoffError> {
    if !is_job_id(&handoff.job_id) {
        return Err(HandoffError::NotAJobFolder);
    }
    let job_dir = quarantine_dir.join(&handoff.job_id);
    existing(&job_dir, "the job's folder")?;
    verify(&job_dir, &handoff.job_id, handoff)?;
    let manifest = serde_json::to_vec_pretty(handoff).map_err(io::Error::from)?;
    if manifest.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(too_large());
    }
    Ok(write_atomically(&job_dir.join(MANIFEST), &manifest)?)
}

/// Reads one entry of the quarantine folder. `None`: not ready, so it still belongs to its writer.
pub fn read_ready(job_dir: &Path) -> Result<Option<Handoff>, HandoffError> {
    let id = job_dir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_job_id(name));
    let folder = fs::symlink_metadata(job_dir)?;
    if is_reparse_point(&folder) {
        // Not followed even to look for a manifest: it can point to another computer.
        return match id {
            Some(_) => Err(rejected("the job's folder is a link")),
            None => Ok(None),
        };
    }
    if !folder.is_dir() {
        return Ok(None);
    }
    let manifest = job_dir.join(MANIFEST);
    match fs::symlink_metadata(&manifest) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(_) if id.is_none() => return Err(HandoffError::NotAJobFolder),
        Ok(metadata) if is_reparse_point(&metadata) || !metadata.is_file() => {
            return Err(rejected("the manifest is not a regular file"));
        }
        Ok(_) => {}
    }
    let mut content = Vec::new();
    File::open(&manifest)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut content)?;
    if content.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(too_large());
    }
    let handoff = parse(&content)?;
    verify(job_dir, id.unwrap_or_default(), &handoff)?;
    Ok(Some(handoff))
}

fn too_large() -> HandoffError {
    rejected(format!(
        "the manifest is larger than {MAX_MANIFEST_BYTES} bytes"
    ))
}

fn parse(manifest: &[u8]) -> Result<Handoff, HandoffError> {
    // The parser's own message can quote any amount of the file.
    let invalid = |e: serde_json::Error| {
        rejected(format!(
            "the manifest is not valid at line {}, column {}",
            e.line(),
            e.column()
        ))
    };
    // First, because a later version may look different everywhere else.
    let Versioned { version } = serde_json::from_slice(manifest).map_err(invalid)?;
    check_version(version)?;
    serde_json::from_slice(manifest).map_err(invalid)
}

fn check_version(version: u32) -> Result<(), HandoffError> {
    if version == VERSION {
        return Ok(());
    }
    Err(rejected(format!(
        "manifest version {version} is not supported, only {VERSION}"
    )))
}

/// Used by both sides, so nothing is written that would be refused later.
fn verify(job_dir: &Path, id: &str, handoff: &Handoff) -> Result<(), HandoffError> {
    check_version(handoff.version)?;
    if handoff.job_id != id {
        return Err(rejected("the manifest belongs to another job id"));
    }
    let is_hex = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
    if handoff.info_hash.len() != 40 || !handoff.info_hash.bytes().all(is_hex) {
        return Err(rejected("the info hash is not 40 lowercase hex digits"));
    }
    if handoff.files.is_empty() {
        return Err(rejected("the manifest lists no files"));
    }
    let entries: Vec<TorrentEntry> = handoff
        .files
        .iter()
        .map(|file| TorrentEntry {
            path: file.path.clone(),
            kind: EntryKind::File,
        })
        .collect();
    check_paths(&handoff.torrent_name, &entries).map_err(|e| rejected(e.to_string()))?;
    for file in &handoff.files {
        verify_file(job_dir, file)?;
    }
    Ok(())
}

fn verify_file(job_dir: &Path, file: &HandoffFile) -> Result<(), HandoffError> {
    let shown = format!("{:?}", file.path.join("/"));
    let mut current = job_dir.join("files");
    let mut metadata = existing(&current, "the files folder")?;
    for component in &file.path {
        current.push(component);
        metadata = existing(&current, &shown)?;
    }
    if !metadata.is_file() {
        return Err(rejected(format!("{shown} is not a regular file")));
    }
    if metadata.len() != file.size {
        return Err(rejected(format!(
            "{shown} has {} bytes, the manifest says {}",
            metadata.len(),
            file.size
        )));
    }
    Ok(())
}

fn existing(path: &Path, shown: &str) -> Result<Metadata, HandoffError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if is_reparse_point(&metadata) => {
            Err(rejected(format!("{shown} is a link or inside one")))
        }
        Ok(metadata) => Ok(metadata),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Err(rejected(format!("{shown} is missing")))
        }
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
pub(crate) mod tests;
