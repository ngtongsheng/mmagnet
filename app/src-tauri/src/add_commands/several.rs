//! Several torrents at once. The page gets a number and a name for each, asks for each file list on its own, so that one
//! slow magnet link holds back no other, and sends back which files of which numbers to add. The torrents stay here.

use std::collections::HashMap;
use std::path::Path;

use mmagnet::pasted;
use mmagnet::worker::ipc::{Preview, Request, Response, Source};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, Url};

use super::{
    Ask, Held, Kept, OpenPreview, Torrent, fetched, jobs, out_of_date, read_source, repeat,
    shown_name,
};
use crate::clicked::{Handed, Target};
use crate::file_choice::{Offer, offer};
use crate::job_commands::{load, run, send};
use crate::queue_snapshot::{UNEXPECTED, one_line};
use crate::vpn_commands::sentence;

/// The torrents of the open review. The number of an entry is its place.
#[derive(Debug)]
pub(super) struct Review {
    entries: Vec<Entry>,
    /// For each info hash the entry that has it; any other one with the same hash is its twin. The entries whose hash is
    /// known at the start come first, in their order, and a linked .torrent file once it is here.
    owners: HashMap<String, usize>,
}

#[derive(Debug)]
struct Entry {
    state: EntryState,
    /// The page has its file list, so it can be added.
    listed: bool,
}

#[derive(Debug, Clone)]
enum EntryState {
    /// A link to a .torrent file, which the worker fetches when the list is asked for.
    Link(String),
    Ready(Torrent),
    /// Why its file could not be read.
    Unreadable(String),
}

/// What the page gets of a new review.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename = "several", rename_all = "camelCase")]
pub(super) struct Listed {
    entries: Vec<Named>,
    /// How much of what was handed over is no torrent.
    left_out: usize,
}

#[derive(Debug, Serialize)]
struct Named {
    entry: usize,
    name: String,
}

/// What the page gets of one entry.
#[derive(Debug, Serialize)]
pub struct EntryOffer {
    #[serde(flatten)]
    offer: Offer,
    /// The job that has the torrent already.
    #[serde(skip_serializing_if = "Option::is_none")]
    repeat: Option<repeat::Repeat>,
    /// The other entry that is the same torrent.
    #[serde(skip_serializing_if = "Option::is_none")]
    twin: Option<usize>,
}

/// The files to add of one entry.
#[derive(Debug, Deserialize)]
pub struct Pick {
    entry: usize,
    files: Vec<usize>,
}

/// The number of an entry with what to ask for, or why it cannot be added.
type AddRequest = (usize, Result<Request, String>);

/// What became of one entry.
#[derive(Debug, Serialize)]
pub struct Added {
    entry: usize,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    /// The new job.
    Id(String),
    Problem(String),
}

/// Reads the files, but asks nobody for anything.
pub(super) fn review(handed: Handed) -> (Review, Listed) {
    let mut owners = HashMap::new();
    let (entries, names) = handed
        .torrents
        .into_iter()
        .enumerate()
        .map(|(entry, target)| {
            let (name, state) = opened(target, entry);
            if let EntryState::Ready((source, _)) = &state
                && let Some(hash) = source.info_hash()
            {
                owners.entry(hash).or_insert(entry);
            }
            let listed = false;
            (Entry { state, listed }, Named { entry, name })
        })
        .unzip();
    let listed = Listed {
        entries: names,
        left_out: handed.left_out,
    };
    (Review { entries, owners }, listed)
}

fn opened(target: Target, entry: usize) -> (String, EntryState) {
    match target {
        Target::Path(path) => {
            if let Some(url) = path.to_str().filter(|text| pasted::torrent_link(text)) {
                return (linked_name(url), EntryState::Link(url.to_owned()));
            }
            match read_source(&path) {
                Ok(source) => {
                    let name = match &source {
                        Source::Magnet(link) => magnet_name(link, source.info_hash()),
                        Source::Torrent(_) => shown_name(&path),
                    };
                    let origin = source.origin(&path);
                    (name, EntryState::Ready((source, origin)))
                }
                Err(problem) => (shown_name(&path), EntryState::Unreadable(problem)),
            }
        }
        Target::Torrent(torrent) => (
            // It arrives without a name; its file list brings one.
            format!("Copied .torrent file {}", entry + 1),
            EntryState::Ready((Source::Torrent(torrent), None)),
        ),
        // Nothing hands over one review inside another.
        Target::Several(_) => (String::new(), EntryState::Unreadable(out_of_date())),
    }
}

/// The name that the link gives, else the start of its hash.
fn magnet_name(link: &str, info_hash: Option<String>) -> String {
    let given = Url::parse(link).ok().and_then(|url| {
        url.query_pairs()
            .find(|(key, _)| key == "dn")
            .map(|(_, name)| one_line(&name))
    });
    given.filter(|name| !name.is_empty()).unwrap_or_else(|| {
        let short: String = info_hash.unwrap_or_default().chars().take(8).collect();
        format!("Magnet link {short}").trim_end().to_owned()
    })
}

/// The last part of the link's path. The rest can hold a private key.
fn linked_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    shown_name(Path::new(path))
}

impl Kept {
    fn review(&mut self, token: u64) -> Result<&mut Review, String> {
        match &mut self.held {
            Some(Held::Several(review)) if self.newest == token => Ok(review),
            _ => Err(out_of_date()),
        }
    }
}

impl Review {
    fn entry(&mut self, entry: usize) -> Result<&mut Entry, String> {
        self.entries.get_mut(entry).ok_or_else(out_of_date)
    }
}

impl OpenPreview {
    fn entry_state(&self, token: u64, entry: usize) -> Result<EntryState, String> {
        let mut kept = self.kept();
        Ok(kept.review(token)?.entry(entry)?.state.clone())
    }

    /// Keeps what the page can add from now on. The answer is the entry that this one is a twin of.
    fn keep_listed(
        &self,
        token: u64,
        entry: usize,
        torrent: Torrent,
    ) -> Result<Option<usize>, String> {
        let hash = torrent.0.info_hash();
        let mut kept = self.kept();
        let review = kept.review(token)?;
        *review.entry(entry)? = Entry {
            state: EntryState::Ready(torrent),
            listed: true,
        };
        let owner = hash.map(|hash| *review.owners.entry(hash).or_insert(entry));
        Ok(owner.filter(|owner| *owner != entry))
    }

    /// What to ask the worker for, in the order of the review.
    fn add_several_requests(
        &self,
        token: u64,
        mut picks: Vec<Pick>,
    ) -> Result<Vec<AddRequest>, String> {
        let mut kept = self.kept();
        let review = kept.review(token)?;
        picks.sort_by_key(|pick| pick.entry);
        let request = |Pick { entry, files }| {
            let request = match review.entries.get(entry) {
                Some(Entry {
                    state: EntryState::Ready((source, origin)),
                    listed: true,
                }) => Ok(Request::Add {
                    source: source.clone(),
                    files: Some(files),
                    origin: origin.clone(),
                }),
                _ => Err("its file list is not here".to_owned()),
            };
            (entry, request)
        };
        Ok(picks.into_iter().map(request).collect())
    }
}

/// The file list of one entry, and whether it repeats a job or another entry. Nothing is locked while the worker is
/// asked, and the answer is dropped if the review is not the newest one any more.
fn list(
    open: &OpenPreview,
    token: u64,
    entry: usize,
    ask: Ask<'_>,
) -> Result<(Preview, Option<repeat::Repeat>, Option<usize>), String> {
    let torrent = match open.entry_state(token, entry)? {
        EntryState::Link(url) => (fetched(ask, &url)?, None),
        EntryState::Ready(torrent) => torrent,
        EntryState::Unreadable(problem) => return Err(problem),
    };
    let request = Request::Preview {
        source: torrent.0.clone(),
    };
    let Response::Preview(preview) = ask(&request)? else {
        return Err(UNEXPECTED.to_owned());
    };
    let repeat = match torrent.0.info_hash() {
        Some(hash) => repeat::find(&hash, &jobs(ask)?),
        None => None,
    };
    let twin = open.keep_listed(token, entry, torrent)?;
    Ok((preview, repeat, twin))
}

/// One after the other; a failure stops none of the rest.
fn add(requests: Vec<AddRequest>, ask: Ask<'_>) -> Vec<Added> {
    let added = |request: Result<Request, String>| match ask(&request?)? {
        Response::Added { id } => Ok(id),
        _ => Err(UNEXPECTED.to_owned()),
    };
    requests
        .into_iter()
        .map(|(entry, request)| Added {
            entry,
            outcome: match added(request) {
                Ok(id) => Outcome::Id(id),
                Err(problem) => Outcome::Problem(sentence(&problem)),
            },
        })
        .collect()
}

/// Lists the files of one torrent of the review. A magnet link can take up to a minute.
#[tauri::command]
pub async fn list_entry(app: AppHandle, token: u64, entry: usize) -> Result<EntryOffer, String> {
    run("Cannot list the files", move || {
        let config = load()?;
        let ask = |request: &Request| send(&config, request);
        let (preview, repeat, twin) = list(&app.state::<OpenPreview>(), token, entry, &ask)?;
        Ok(EntryOffer {
            offer: offer(preview, &config),
            repeat,
            twin,
        })
    })
    .await
}

/// Adds the picked torrents of the review, which stays open for those that failed.
#[tauri::command]
pub async fn add_several(
    open: State<'_, OpenPreview>,
    token: u64,
    picks: Vec<Pick>,
) -> Result<Vec<Added>, String> {
    let requests = open.add_several_requests(token, picks);
    run("Cannot add", move || {
        let config = load()?;
        Ok(add(requests?, &|request| send(&config, request)))
    })
    .await
}

#[cfg(test)]
mod tests;
