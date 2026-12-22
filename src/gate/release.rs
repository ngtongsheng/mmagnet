//! Moves files out of quarantine, always marked as coming from the internet.

use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use super::{FinishedJob, HeldReason, JobError};

#[derive(Debug)]
pub enum ReleaseError {
    /// Files held for this reason never leave quarantine.
    Refused(HeldReason),
    Job(JobError),
    Move(io::Error),
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(reason) => write!(f, "a file held as {reason} cannot be released"),
            Self::Job(e) => e.fmt(f),
            Self::Move(e) => write!(f, "file not moved: {e}"),
        }
    }
}

impl std::error::Error for ReleaseError {}

/// Moves a held file out on the user's explicit decision. `reason` is the one the gate gave.
pub fn release(
    job: &FinishedJob<'_>,
    file_index: usize,
    reason: HeldReason,
    output_dir: &Path,
) -> Result<PathBuf, ReleaseError> {
    match reason {
        HeldReason::Threat | HeldReason::Missing => return Err(ReleaseError::Refused(reason)),
        HeldReason::NotAllowlisted
        | HeldReason::TypeMismatch
        | HeldReason::Unscanned
        | HeldReason::NotMoved => {}
    }
    let path = job.file_path(file_index).map_err(ReleaseError::Job)?;
    move_out(job, path, output_dir).map_err(ReleaseError::Move)
}

/// Marks one file and moves it to `<output_dir>/<torrent name>/<path>`. On error the file is still in
/// quarantine. The job's paths must have passed `check_paths`.
pub(super) fn move_out(
    job: &FinishedJob<'_>,
    path: &[String],
    output_dir: &Path,
) -> io::Result<PathBuf> {
    let source = quarantined_file(job, path)?;
    let destination = prepare_destination(job.torrent_name, path, output_dir)?;
    mark_as_downloaded(&source)?;
    match fs::hard_link(&source, &destination) {
        // Unlike a rename, a hard link never replaces an existing file, and it keeps the mark.
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(destination_exists()),
        // Another volume, or a file system without hard links.
        Err(_) => copy_to_new(&source, &destination)?,
    }
    if let Err(e) = fs::remove_file(&source) {
        fs::remove_file(&destination)?;
        return Err(e);
    }
    Ok(destination)
}

/// The path of a job's file, refused unless it is a regular file reached without any reparse point.
/// The quarantine folder itself is the user's choice and may be one.
pub(super) fn quarantined_file(job: &FinishedJob<'_>, path: &[String]) -> io::Result<PathBuf> {
    let mut current = job.dir.to_owned();
    let mut metadata = refuse_reparse_point(&current)?;
    for component in path {
        current.push(component);
        metadata = refuse_reparse_point(&current)?;
    }
    if !metadata.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    Ok(current)
}

fn prepare_destination(
    torrent_name: &str,
    path: &[String],
    output_dir: &Path,
) -> io::Result<PathBuf> {
    fs::create_dir_all(output_dir)?;
    let mut current = output_dir.join(torrent_name);
    for component in path {
        match fs::create_dir(&current) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
        if !refuse_reparse_point(&current)?.is_dir() {
            return Err(destination_exists());
        }
        current.push(component);
    }
    Ok(current)
}

fn copy_to_new(source: &Path, destination: &Path) -> io::Result<()> {
    let mut output = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
    {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(destination_exists()),
        opened => opened?,
    };
    let copied = mark_as_downloaded(destination)
        .and_then(|()| io::copy(&mut File::open(source)?, &mut output))
        .and_then(|_| output.sync_all());
    drop(output);
    if let Err(e) = copied {
        fs::remove_file(destination)?;
        return Err(e);
    }
    Ok(())
}

fn destination_exists() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        "the output folder already has something with this name",
    )
}

fn refuse_reparse_point(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if is_reparse_point(&metadata) {
        return Err(io::Error::other("path contains a link or junction"));
    }
    Ok(metadata)
}

#[cfg(windows)]
fn is_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(metadata: &Metadata) -> bool {
    metadata.is_symlink()
}

/// Writes the Mark of the Web, so Windows and Office treat the file as untrusted.
#[cfg(windows)]
fn mark_as_downloaded(path: &Path) -> io::Result<()> {
    const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let describe = |e: io::Error| io::Error::new(e.kind(), format!("Mark of the Web not set: {e}"));
    fs::write(&stream, MARK).map_err(describe)?;
    if fs::read(&stream).map_err(describe)? != MARK.as_bytes() {
        return Err(io::Error::other("Mark of the Web not set"));
    }
    Ok(())
}

/// Elsewhere `name:Zone.Identifier` would be a separate ordinary file, so nothing can be marked.
#[cfg(not(windows))]
fn mark_as_downloaded(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Mark of the Web is only supported on Windows",
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_copy_used_across_volumes_is_marked_and_never_overwrites() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (source, target) = (dir.path().join("a.srt"), dir.path().join("b.srt"));
        fs::write(&source, "new").expect("write");
        copy_to_new(&source, &target).expect("copied");
        assert_eq!(fs::read_to_string(&target).expect("read"), "new");
        let mut stream = target.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        assert!(
            fs::read_to_string(stream)
                .expect("mark")
                .contains("ZoneId=3")
        );

        fs::write(&target, "mine").expect("write");
        let error = copy_to_new(&source, &target).expect_err("destination exists");
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&target).expect("read"), "mine");
    }
}
