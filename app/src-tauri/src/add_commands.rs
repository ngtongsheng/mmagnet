//! What the add dialog asks for. The page sends what the user typed, the names of suggestions, a click's number or "browse", and gets the file
//! list with a token, the job that has the torrent already, or a review of several torrents.
//! The torrent and the path of its file stay here.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mmagnet::config::downloads_dir;
use mmagnet::pasted;
use mmagnet::suggestions;
use mmagnet::text::printable;
use mmagnet::worker::ipc::{Request, Response, Source};
use mmagnet::worker::queue::Job;
use serde::{Deserialize, Serialize};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::clicked::{Clicked, Target};
use crate::file_choice::{Offer, offer};
use crate::job_commands::{load, run, send};
use crate::queue_snapshot::UNEXPECTED;

mod repeat;
pub mod several;
pub mod web;

#[derive(Debug, Serialize)]
pub struct Suggestion {
    name: String,
    /// Seconds since the file was written.
    age: u64,
}

/// What to open: `{ typed }`, `{ suggestion }`, `{ suggestions }`, `{ clicked }`, `{ browse: null }` or `{ again }`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    Typed(String),
    /// The name of a listed file.
    Suggestion(String),
    /// The names of listed files.
    Suggestions(Vec<String>),
    /// The number of a click.
    Clicked(u64),
    Browse(()),
    /// The token of a repeat: download it once more.
    Again(u64),
}

#[derive(Debug, Serialize)]
pub struct PreviewAnswer {
    token: u64,
    #[serde(flatten)]
    shown: Shown,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Shown {
    Torrent(Offer),
    Web(web::Offered),
    Repeat(repeat::Repeat),
    Several(several::Listed),
}

/// A torrent and the file it was read from.
type Torrent = (Source, Option<PathBuf>);

/// Asks the worker, over a connection of its own.
type Ask<'a> = &'a dyn Fn(&Request) -> Result<Response, String>;

/// What the open dialog is about.
#[derive(Debug)]
enum Held {
    Torrent(Source, Option<PathBuf>),
    Web(web::Download),
    /// A torrent that waits for the answer to the repeat question.
    Repeat(Source, Option<PathBuf>),
    Several(several::Review),
}

/// What the open dialog is about: a torrent, a repeat of one, several torrents or a web download. Only the newest request's one is kept, so an answer that
/// comes late replaces nothing, and an old token adds nothing.
#[derive(Debug, Default)]
pub struct OpenPreview(Mutex<Kept>);

#[derive(Debug, Default)]
struct Kept {
    newest: u64,
    held: Option<Held>,
}

impl OpenPreview {
    fn begin(&self) -> u64 {
        let mut kept = self.kept();
        kept.newest += 1;
        kept.held = None;
        kept.newest
    }

    fn keep(&self, token: u64, held: Held) {
        let mut kept = self.kept();
        if kept.newest == token {
            kept.held = Some(held);
        }
    }

    fn add_request(&self, token: u64, files: Vec<usize>) -> Result<Request, String> {
        let kept = self.kept();
        let Some(Held::Torrent(source, origin)) = kept.of(token) else {
            return Err(out_of_date());
        };
        Ok(Request::Add {
            source: source.clone(),
            files: Some(files),
            origin: origin.clone(),
        })
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        // Every change is a single assignment, so a panic elsewhere leaves nothing half done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    fn of(&self, token: u64) -> Option<&Held> {
        self.held.as_ref().filter(|_| self.newest == token)
    }
}

fn out_of_date() -> String {
    "this file list is out of date, open the torrent again".to_owned()
}

/// The .torrent files of the Downloads folder that are not in the queue, newest first.
#[tauri::command]
pub async fn list_suggestions() -> Result<Vec<Suggestion>, String> {
    run("Cannot read the Downloads folder", || {
        let config = load()?;
        let queued = queued(&|request| send(&config, request))?;
        Ok(downloads_dir()
            .map(|folder| suggestions_in(&folder, &queued))
            .unwrap_or_default())
    })
    .await
}

/// Lists the files of a torrent, says that it repeats a job, names several torrents, or asks what is behind a web link. `None`: the user closed the file dialog without a choice. A magnet link can take up
/// to a minute, over a connection of its own.
#[tauri::command]
pub async fn open_preview(
    window: WebviewWindow,
    open: State<'_, OpenPreview>,
    choice: Choice,
) -> Result<Option<PreviewAnswer>, String> {
    let (token, again) = match &choice {
        Choice::Again(old) => open.again(*old).map(|(token, held)| (token, Some(held)))?,
        _ => (open.begin(), None),
    };
    let found = run("Cannot list the files", move || {
        let config = load()?;
        let ask = |request: &Request| send(&config, request);
        let (source, origin) = if let Some(Held::Torrent(source, origin)) = again {
            (source, origin)
        } else {
            let Some(target) = chosen(&ask, choice, &window)? else {
                return Ok(None);
            };
            let target = match target {
                Target::Several(handed) => {
                    let (review, listed) = several::review(handed);
                    return Ok(Some((Held::Several(review), Shown::Several(listed))));
                }
                one => one,
            };
            if let Some(url) = web::link(&target) {
                let (download, offered) = web::preview(&config, url)?;
                return Ok(Some((Held::Web(download), Shown::Web(offered))));
            }
            let (source, origin) = source_of(&ask, target)?;
            if let Some(hash) = source.info_hash()
                && let Some(found) = repeat::find(&hash, &jobs(&ask)?)
            {
                return Ok(Some((Held::Repeat(source, origin), Shown::Repeat(found))));
            }
            (source, origin)
        };
        let request = Request::Preview {
            source: source.clone(),
        };
        let Response::Preview(preview) = ask(&request)? else {
            return Err(UNEXPECTED.to_owned());
        };
        let offered = Shown::Torrent(offer(preview, &config));
        Ok(Some((Held::Torrent(source, origin), offered)))
    })
    .await?;
    Ok(found.map(|(held, shown)| {
        open.keep(token, held);
        PreviewAnswer { token, shown }
    }))
}

/// Adds the torrent of the open file list; the answer is the new job's id.
#[tauri::command]
pub async fn add_job(
    open: State<'_, OpenPreview>,
    token: u64,
    files: Vec<usize>,
) -> Result<String, String> {
    let request = open.add_request(token, files);
    run("Cannot add", move || {
        let Response::Added { id } = send(&load()?, &request?)? else {
            return Err(UNEXPECTED.to_owned());
        };
        Ok(id)
    })
    .await
}

/// The jobs of the queue, in the order they were added.
fn jobs(ask: Ask<'_>) -> Result<Vec<Job>, String> {
    let Response::Jobs(jobs) = ask(&Request::List)? else {
        return Err(UNEXPECTED.to_owned());
    };
    Ok(jobs.into_iter().map(|status| status.job).collect())
}

/// The info hashes of the queue.
fn queued(ask: Ask<'_>) -> Result<Vec<String>, String> {
    Ok(jobs(ask)?.into_iter().map(|job| job.info_hash).collect())
}

fn scan(folder: &Path, queued: &[String]) -> Vec<PathBuf> {
    let queued: HashSet<&str> = queued.iter().map(String::as_str).collect();
    suggestions::scan(folder, &queued)
}

pub fn shown_name(path: &Path) -> String {
    printable(&path.file_name().unwrap_or_default().to_string_lossy())
}

fn suggestions_in(folder: &Path, queued: &[String]) -> Vec<Suggestion> {
    let age = |path: &Path| {
        let written = fs::metadata(path).and_then(|metadata| metadata.modified());
        // A time in the future counts as now.
        written.ok()?.elapsed().ok().map(|age| age.as_secs())
    };
    scan(folder, queued)
        .iter()
        .map(|path| Suggestion {
            name: shown_name(path),
            age: age(path).unwrap_or(0),
        })
        .collect()
}

const GONE: &str = "that file is not in the Downloads folder any more";

/// The file of a suggestion. Only a name from a fresh scan is taken, so the page cannot name any other file.
fn suggestion_path(folder: &Path, queued: &[String], name: &str) -> Result<PathBuf, String> {
    named(scan(folder, queued), name).ok_or_else(|| GONE.to_owned())
}

/// The files of several suggestions, in the order of their names. One that is gone is left out.
fn suggestion_paths(folder: &Path, queued: &[String], names: &[String]) -> Result<Target, String> {
    let listed = scan(folder, queued);
    let found: Vec<Target> = names
        .iter()
        .filter_map(|name| named(listed.clone(), name))
        .map(Target::Path)
        .collect();
    let left_out = names.len() - found.len();
    Target::of(found, left_out, GONE).map_err(str::to_owned)
}

fn named(listed: Vec<PathBuf>, name: &str) -> Option<PathBuf> {
    listed.into_iter().find(|path| shown_name(path) == name)
}

const NO_FOLDER: &str = "there is no Downloads folder";

/// What was chosen. `None` if the file dialog was closed.
fn chosen(ask: Ask<'_>, choice: Choice, window: &WebviewWindow) -> Result<Option<Target>, String> {
    let path = match choice {
        Choice::Typed(typed) => Some(typed_path(&typed)?),
        Choice::Suggestion(name) => {
            let folder = downloads_dir().ok_or(NO_FOLDER)?;
            Some(suggestion_path(&folder, &queued(ask)?, &name)?)
        }
        Choice::Suggestions(names) => {
            let folder = downloads_dir().ok_or(NO_FOLDER)?;
            return suggestion_paths(&folder, &queued(ask)?, &names).map(Some);
        }
        Choice::Clicked(number) => return window.state::<Clicked>().target(number).map(Some),
        // Taken before this: its torrent is kept, not chosen again.
        Choice::Again(_) => return Err(out_of_date()),
        Choice::Browse(()) => {
            let picked = window
                .dialog()
                .file()
                .add_filter("Torrent files", &["torrent"])
                .set_parent(window)
                .blocking_pick_files();
            let Some(files) = picked else {
                return Ok(None);
            };
            let files = files
                .into_iter()
                .map(|file| file.into_path().map(Target::Path))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            return Target::of(files, 0, pasted::REFUSED)
                .map(Some)
                .map_err(str::to_owned);
        }
    };
    Ok(path.map(Target::Path))
}

/// The torrent of a target, and the file it was read from. A copied file has none.
/// A link to one is fetched by the worker and has no file either.
fn source_of(ask: Ask<'_>, target: Target) -> Result<Torrent, String> {
    match target {
        Target::Path(path) => {
            if let Some(url) = path.to_str().filter(|text| pasted::torrent_link(text)) {
                return Ok((fetched(ask, url)?, None));
            }
            let source = read_source(&path)?;
            let origin = source.origin(&path);
            Ok((source, origin))
        }
        Target::Torrent(torrent) => Ok((Source::Torrent(torrent), None)),
        // Taken before this: each of them has a list of its own.
        Target::Several(_) => Err(out_of_date()),
    }
}

/// The .torrent file behind a link to one.
fn fetched(ask: Ask<'_>, url: &str) -> Result<Source, String> {
    let url = url.to_owned();
    let Response::Torrent(torrent) = ask(&Request::FetchTorrent { url })? else {
        return Err(UNEXPECTED.to_owned());
    };
    Ok(Source::Torrent(torrent))
}

fn typed_path(typed: &str) -> Result<PathBuf, String> {
    // Explorer's "Copy as path" puts quotes around it.
    let text = typed.trim().trim_matches('"').trim();
    if text.is_empty() {
        return Err("type a link or the path of a .torrent file".to_owned());
    }
    Ok(PathBuf::from(text))
}

/// As `Source::read`, but the error names the file without its folders: the page gets no path.
fn read_source(path: &Path) -> Result<Source, String> {
    Source::read(path).map_err(|problem| match path.file_name() {
        Some(name) => problem.replacen(&path.display().to_string(), &name.to_string_lossy(), 1),
        None => problem,
    })
}

#[cfg(test)]
mod tests;
