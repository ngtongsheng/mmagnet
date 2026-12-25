//! The SHA-256 of a held file, so that the user can compare it before releasing the file.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use aws_lc_rs::digest::{Context, SHA256};

use super::ipc::{Failure, FailureKind};
use super::queue::{FileState, JobState};
use super::{Worker, lock};
use crate::gate::FinishedJob;
use crate::gate::scanner::Scanner;

const PIECE: usize = 1 << 20;

impl<S: Scanner + 'static> Worker<S> {
    /// Changes nothing, so a large file does not keep the user from deleting or releasing.
    pub(super) async fn hash_held(
        self: &Arc<Self>,
        id: String,
        file: usize,
    ) -> Result<String, Failure> {
        let worker = self.clone();
        tokio::task::spawn_blocking(move || worker.hash_blocking(&id, file))
            .await
            .map_err(|e| Failure::new(FailureKind::Failed, e))?
    }

    fn hash_blocking(&self, id: &str, file: usize) -> Result<String, Failure> {
        let failed = |problem: String| Failure::new(FailureKind::Failed, problem);
        let job = lock(&self.queue).get(id)?.clone();
        let state = job.files.iter().find(|f| f.index == file).map(|f| &f.state);
        // Not `Invalid`: a client takes that for an older worker.
        if !matches!(state, Some(FileState::Held { .. })) {
            let problem = format!("job {id} holds no file {file}");
            return Err(Failure::new(FailureKind::Refused, problem));
        }
        if job.state != JobState::Held {
            return Err(failed(format!("job {id} is still {}", job.state)));
        }
        let (name, entries) = self.contents(id).map_err(|e| failed(e.detail))?;
        let files_dir = self.files_dir(id);
        let finished = FinishedJob {
            dir: &files_dir,
            torrent_name: &name,
            entries: &entries,
        };
        finished
            .held_path(file)
            .and_then(|path| sha256(&path))
            .map_err(|e| failed(format!("cannot read the file: {e}")))
    }
}

fn sha256(path: &Path) -> io::Result<String> {
    let mut hashing = Hashing::open(path)?;
    while hashing.read_piece()? {}
    hashing.finish()
}

/// The SHA-256 of a file, read piece by piece.
pub(super) struct Hashing {
    file: File,
    context: Context,
    piece: Vec<u8>,
}

impl Hashing {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            file: File::open(path)?,
            context: Context::new(&SHA256),
            piece: vec![0; PIECE],
        })
    }

    /// False at the end of the file.
    pub(super) fn read_piece(&mut self) -> io::Result<bool> {
        match self.file.read(&mut self.piece) {
            Ok(0) => return Ok(false),
            Ok(length) => self.context.update(&self.piece[..length]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
        Ok(true)
    }

    /// 64 hex characters in lower case.
    pub(super) fn finish(self) -> io::Result<String> {
        let mut hex = String::with_capacity(64);
        for byte in self.context.finish().as_ref() {
            write!(hex, "{byte:02x}").map_err(io::Error::other)?;
        }
        Ok(hex)
    }
}
