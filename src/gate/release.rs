//! Moves files out of quarantine, always marked as coming from the internet.

use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use super::{FinishedJob, HeldReason, JobError};

/// The last number a file gets when its name is taken: `name (99).ext`.
const LAST_NUMBER: u32 = 99;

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
    if !reason.releasable() {
        return Err(ReleaseError::Refused(reason));
    }
    let path = job.file_path(file_index).map_err(ReleaseError::Job)?;
    move_out(job, path, output_dir).map_err(ReleaseError::Move)
}

/// Marks one file and moves it to `<output_dir>/<torrent name>/<path>`, or beside a file that is
/// there already, under a numbered name. Returns the path that was used. On error the file is still
/// in quarantine. The job's paths must have passed `check_paths`.
pub(super) fn move_out(
    job: &FinishedJob<'_>,
    path: &[String],
    output_dir: &Path,
) -> io::Result<PathBuf> {
    let source = quarantined_file(job, path)?;
    let destination = prepare_destination(job.torrent_name, path, output_dir)?;
    mark_as_downloaded(&source)?;
    let destination = put_under_free_name(&destination, |free| link_or_copy(&source, free))?;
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

/// Tries `name.ext`, `name (2).ext` and so on. `put` must fail with `AlreadyExists` on a taken name
/// and never replace it: looking first and moving after would lose a file that appears in between.
fn put_under_free_name(
    wanted: &Path,
    put: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    for number in 1..=LAST_NUMBER {
        let destination = numbered(wanted, number);
        match put(&destination) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
            Ok(()) => return Ok(destination),
        }
    }
    Err(destination_exists())
}

/// The number goes before the last extension, so the file keeps the type that the gate checked.
fn numbered(path: &Path, number: u32) -> PathBuf {
    let name = path.file_name().and_then(OsStr::to_str);
    let Some(name) = name.filter(|_| number > 1) else {
        return path.to_owned();
    };
    path.with_file_name(match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem} ({number}).{extension}"),
        None => format!("{name} ({number})"),
    })
}

fn link_or_copy(source: &Path, destination: &Path) -> io::Result<()> {
    match fs::hard_link(source, destination) {
        // Another volume, or a file system without hard links.
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => copy_to_new(source, destination),
        // Unlike a rename, a hard link never replaces an existing file, and it keeps the mark.
        linked => linked,
    }
}

fn copy_to_new(source: &Path, destination: &Path) -> io::Result<()> {
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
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

pub(crate) fn refuse_reparse_point(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if is_reparse_point(&metadata) {
        return Err(io::Error::other("path contains a link or junction"));
    }
    Ok(metadata)
}

#[cfg(windows)]
pub(crate) fn is_reparse_point(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
pub(crate) fn is_reparse_point(metadata: &Metadata) -> bool {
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

        let used = put_under_free_name(&target, |free| copy_to_new(&source, free)).expect("copied");
        assert_eq!(used, dir.path().join("b (2).srt"));
        assert_eq!(fs::read_to_string(&used).expect("read"), "new");
        assert_eq!(fs::read_to_string(&target).expect("read"), "mine");
    }
}
