//! A torrent whose job is already in the list: the page is told before the file list is asked for.

use mmagnet::text::printable;
use mmagnet::worker::queue::{Job, JobState};
use serde::Serialize;

use super::{Held, OpenPreview, out_of_date};

/// What the page gets of the job in the list.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename = "repeat")]
pub(super) struct Repeat {
    id: String,
    name: String,
    /// The worker refuses a second job while this one is not over.
    unfinished: bool,
    held: bool,
}

/// The job that makes this torrent a repeat: an unfinished one, else the newest one that brought its files. A job that
/// failed, or was rejected or cancelled, brought none.
pub(super) fn find(info_hash: &str, jobs: &[Job]) -> Option<Repeat> {
    let mut same = jobs.iter().filter(|job| job.info_hash == info_hash);
    let job = same
        .clone()
        .find(|job| !job.state.is_final())
        .or_else(|| same.rfind(|job| matches!(job.state, JobState::Done | JobState::Held)))?;
    let short_hash = || job.info_hash.chars().take(8).collect();
    Some(Repeat {
        id: printable(&job.id),
        name: printable(&job.name.clone().unwrap_or_else(short_hash)),
        unfinished: !job.state.is_final(),
        held: job.state == JobState::Held,
    })
}

impl OpenPreview {
    /// Goes on with the torrent of the repeat question, under a new token.
    pub(super) fn again(&self, token: u64) -> Result<(u64, Held), String> {
        let mut kept = self.kept();
        let Some(Held::Repeat(source, origin)) = kept.of(token) else {
            return Err(out_of_date());
        };
        let torrent = Held::Torrent(source.clone(), origin.clone());
        kept.newest += 1;
        kept.held = None;
        Ok((kept.newest, torrent))
    }
}
