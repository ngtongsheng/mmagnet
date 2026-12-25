//! The jobs, saved after every change, and the rules for how their state may change.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::gate::HeldReason;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobState {
    Queued,
    /// Getting and checking the torrent's file list.
    Fetching,
    Downloading,
    /// Complete and stopped; the gate decides about each file.
    Checking,
    Done,
    /// Finished, but at least one file stayed in quarantine.
    Held,
    /// Refused by a safety rule: before anything was downloaded, or when taking in a handoff.
    Rejected,
    Failed,
    Cancelled,
}

impl JobState {
    /// Nothing more happens to the job without the user.
    pub fn is_final(self) -> bool {
        match self {
            Self::Queued | Self::Fetching | Self::Downloading | Self::Checking => false,
            Self::Done | Self::Held | Self::Rejected | Self::Failed | Self::Cancelled => true,
        }
    }

    fn may_become(self, next: Self) -> bool {
        use JobState::*;
        match self {
            Queued => matches!(next, Fetching | Failed | Cancelled),
            // Back in line when the network is lost.
            Fetching => matches!(next, Queued | Downloading | Rejected | Failed | Cancelled),
            Downloading => matches!(next, Queued | Checking | Failed | Cancelled),
            // Not cancellable: files are already leaving quarantine one by one.
            Checking => matches!(next, Done | Held | Rejected | Failed),
            // The last held file was released, or a failed scan gets another try.
            Held => matches!(next, Done | Checking),
            Done | Rejected | Failed | Cancelled => false,
        }
    }
}

impl fmt::Display for JobState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Queued => "queued",
            Self::Fetching => "fetching",
            Self::Downloading => "downloading",
            Self::Checking => "checking",
            Self::Done => "done",
            Self::Held => "held",
            Self::Rejected => "rejected",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum FileState {
    Pending,
    /// Passed the gate and now lives at this path.
    Clean {
        path: PathBuf,
    },
    Held {
        reason: HeldReason,
        detail: String,
    },
    /// Held, then moved out by the user.
    Released {
        path: PathBuf,
    },
}

/// Why a job stays in line until the user resumes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PauseReason {
    User,
    DiskFull,
}

impl fmt::Display for PauseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::User => "paused until you resume it",
            Self::DiskFull => "paused because the disk is full, free some space and resume it",
        })
    }
}

/// How far an unfinished download got before it went back in line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reached {
    pub done_bytes: u64,
    pub total_bytes: u64,
}

/// A file the job downloads. Names come from strangers and may hold control characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobFile {
    /// Position in the torrent's file list.
    pub index: usize,
    pub path: Vec<String>,
    pub size: u64,
    pub state: FileState,
}

/// Where a web download comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebSource {
    /// Can hold a private key, so it stays in the worker: clients get it empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// What the file must have, as 64 hex characters in lower case.
    pub sha256: Option<String>,
    /// The server's `ETag` or `Last-Modified` for what is on disk. Clients get none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validator: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    /// Also the name of the job's folder in quarantine.
    pub id: String,
    /// Untrusted. For a magnet link it is a guess until the file list is known.
    pub name: Option<String>,
    /// Empty for a web download.
    pub info_hash: String,
    /// The link, if the job was not added from a .torrent file.
    pub magnet: Option<String>,
    /// Absolute path of the .torrent file the job was added from, if the client sent it.
    #[serde(default)]
    pub origin: Option<PathBuf>,
    /// File positions the user picked. `None` picks every allowlisted file.
    pub requested: Option<Vec<usize>>,
    /// Downloaded by another install and handed over. There is no .torrent file, so `name` and
    /// `files` are all that is known about its content.
    #[serde(default)]
    pub imported: bool,
    /// Set for a web download. Its `name` and `files` are what the user agreed to.
    #[serde(default)]
    pub web: Option<WebSource>,
    pub state: JobState,
    /// Set while the job is paused. It is `Queued` then, or on its way there while its transfer ends.
    #[serde(default)]
    pub paused: Option<PauseReason>,
    /// Why the job was rejected or failed, or what went wrong on the side.
    pub detail: Option<String>,
    /// The picked files. Empty until the file list is known.
    pub files: Vec<JobFile>,
    /// Kept while the download is not complete, so a job in line still has its numbers.
    #[serde(default)]
    pub reached: Option<Reached>,
}

impl Job {
    /// Whether the worker has something to do for the job without a new request.
    pub fn needs_worker(&self) -> bool {
        let is_paused = self.state == JobState::Queued && self.paused.is_some();
        !self.state.is_final() && !is_paused
    }

    /// The job as clients may see it.
    pub fn without_link(&self) -> Self {
        let mut job = self.clone();
        if let Some(web) = &mut job.web {
            web.url.clear();
            web.validator = None;
        }
        job
    }
}

pub struct NewJob {
    pub name: Option<String>,
    pub info_hash: String,
    pub magnet: Option<String>,
    /// Contents of the .torrent file, if there is one.
    pub torrent: Option<Vec<u8>>,
    /// Where the user keeps that file.
    pub origin: Option<PathBuf>,
    pub requested: Option<Vec<usize>>,
}

#[derive(Debug)]
pub enum QueueError {
    NoSuchJob(String),
    /// Another job is already working on the same torrent or link.
    Duplicate(String),
    NotAllowed {
        from: JobState,
        to: JobState,
    },
    Save(io::Error),
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchJob(id) => write!(f, "there is no job {id:?}"),
            Self::Duplicate(id) => write!(f, "this download is already in the queue as job {id}"),
            Self::NotAllowed { from, to } => write!(f, "a {from} job cannot become {to}"),
            Self::Save(e) => write!(f, "cannot save the queue: {e}"),
        }
    }
}

impl std::error::Error for QueueError {}

pub struct Queue {
    state_dir: PathBuf,
    jobs: Vec<Job>,
}

impl Queue {
    /// Reads the saved jobs. Those whose download was interrupted go back in line; those being
    /// checked stay in `Checking`, because their download must not start again.
    pub fn open(state_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(state_dir.join("torrents"))?;
        let jobs = match fs::read(jobs_file(state_dir)) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut queue = Self {
            state_dir: state_dir.to_owned(),
            jobs,
        };
        for job in &mut queue.jobs {
            if matches!(job.state, JobState::Fetching | JobState::Downloading) {
                job.state = JobState::Queued;
            }
        }
        Ok(queue)
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    pub fn get(&self, id: &str) -> Result<&Job, QueueError> {
        self.position(id).map(|index| &self.jobs[index])
    }

    /// Adds a job at the end of the line and returns its id. `taken` tells which ids are used
    /// elsewhere: folders of another install can be in the same quarantine.
    pub fn add(&mut self, new: NewJob, taken: impl Fn(&str) -> bool) -> Result<String, QueueError> {
        if let Some(job) = self
            .jobs
            .iter()
            .find(|job| !job.state.is_final() && job.info_hash == new.info_hash)
        {
            return Err(QueueError::Duplicate(job.id.clone()));
        }
        let id = self.new_id(taken);
        if let Some(torrent) = &new.torrent {
            self.save_torrent(&id, torrent)?;
        }
        self.push(Job {
            id: id.clone(),
            name: new.name,
            info_hash: new.info_hash,
            magnet: new.magnet,
            origin: new.origin,
            requested: new.requested,
            imported: false,
            web: None,
            state: JobState::Queued,
            paused: None,
            detail: None,
            files: Vec::new(),
            reached: None,
        })?;
        Ok(id)
    }

    /// Like [`Self::add`], for one file of this name and size behind a link.
    pub fn add_web(
        &mut self,
        web: WebSource,
        name: String,
        size: u64,
        taken: impl Fn(&str) -> bool,
    ) -> Result<String, QueueError> {
        let same = |job: &&Job| job.web.as_ref().is_some_and(|other| other.url == web.url);
        let mut unfinished = self.jobs.iter().filter(|job| !job.state.is_final());
        if let Some(job) = unfinished.find(same) {
            return Err(QueueError::Duplicate(job.id.clone()));
        }
        let id = self.new_id(taken);
        self.push(Job {
            id: id.clone(),
            files: vec![JobFile {
                index: 0,
                path: vec![name.clone()],
                size,
                state: FileState::Pending,
            }],
            name: Some(name),
            info_hash: String::new(),
            magnet: None,
            origin: None,
            requested: None,
            imported: false,
            web: Some(web),
            state: JobState::Queued,
            paused: None,
            detail: None,
            reached: None,
        })?;
        Ok(id)
    }

    fn new_id(&self, taken: impl Fn(&str) -> bool) -> String {
        loop {
            let id = random_id();
            if self.position(&id).is_err() && !taken(&id) {
                return id;
            }
        }
    }

    /// Takes in a job of another install under its own id, which the queue must not know yet.
    pub fn import(&mut self, job: Job) -> Result<(), QueueError> {
        self.push(job)
    }

    fn push(&mut self, job: Job) -> Result<(), QueueError> {
        self.jobs.push(job);
        self.save().inspect_err(|_| {
            self.jobs.pop();
        })
    }

    /// Edits a job and saves it. Nothing changes if the new state is not allowed or saving fails.
    /// A job that is complete or has ended is no longer paused.
    pub fn change(&mut self, id: &str, edit: impl FnOnce(&mut Job)) -> Result<(), QueueError> {
        let index = self.position(id)?;
        let mut job = self.jobs[index].clone();
        let from = job.state;
        edit(&mut job);
        let to = job.state;
        if from != to && !from.may_become(to) {
            return Err(QueueError::NotAllowed { from, to });
        }
        if to == JobState::Checking || to.is_final() {
            job.paused = None;
        }
        // The download is complete.
        if to == JobState::Checking {
            job.reached = None;
        }
        let previous = std::mem::replace(&mut self.jobs[index], job);
        self.save().inspect_err(|_| self.jobs[index] = previous)
    }

    /// Stops a job whose change could not be saved, in memory only. A restarted worker continues
    /// from the last saved state.
    pub fn fail_unsaved(&mut self, id: &str, problem: &QueueError) {
        if let Ok(index) = self.position(id) {
            self.jobs[index].state = JobState::Failed;
            self.jobs[index].paused = None;
            self.jobs[index].detail = Some(problem.to_string());
        }
    }

    pub fn remove(&mut self, id: &str) -> Result<(), QueueError> {
        let index = self.position(id)?;
        let job = self.jobs.remove(index);
        if let Err(e) = self.save() {
            self.jobs.insert(index, job);
            return Err(e);
        }
        match fs::remove_file(self.torrent_file(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(QueueError::Save(e)),
            _ => Ok(()),
        }
    }

    /// The job's .torrent contents. A magnet link has none until its metadata was fetched.
    pub fn torrent(&self, id: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.torrent_file(id)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn save_torrent(&self, id: &str, torrent: &[u8]) -> Result<(), QueueError> {
        write_atomically(&self.torrent_file(id), torrent).map_err(QueueError::Save)
    }

    fn position(&self, id: &str) -> Result<usize, QueueError> {
        self.jobs
            .iter()
            .position(|job| job.id == id)
            .ok_or_else(|| QueueError::NoSuchJob(id.to_owned()))
    }

    fn torrent_file(&self, id: &str) -> PathBuf {
        self.state_dir
            .join("torrents")
            .join(format!("{id}.torrent"))
    }

    fn save(&self) -> Result<(), QueueError> {
        serde_json::to_vec_pretty(&self.jobs)
            .map_err(io::Error::from)
            .and_then(|bytes| write_atomically(&jobs_file(&self.state_dir), &bytes))
            .map_err(QueueError::Save)
    }
}

fn jobs_file(state_dir: &Path) -> PathBuf {
    state_dir.join("jobs.json")
}

/// A crash leaves either the old or the new content, never a mix.
pub(crate) fn write_atomically(path: &Path, content: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

/// Eight hex digits: short enough to type. The standard library seeds `RandomState` from the OS.
fn random_id() -> String {
    let random = RandomState::new().build_hasher().finish();
    format!("{:08x}", random >> 32)
}

/// Whether a name could come from `random_id`.
pub fn is_job_id(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const ALL_STATES: [JobState; 9] = [
        JobState::Queued,
        JobState::Fetching,
        JobState::Downloading,
        JobState::Checking,
        JobState::Done,
        JobState::Held,
        JobState::Rejected,
        JobState::Failed,
        JobState::Cancelled,
    ];

    fn new_job(info_hash: &str) -> NewJob {
        NewJob {
            name: Some("Some \u{202E}Show".to_owned()),
            info_hash: info_hash.to_owned(),
            magnet: None,
            torrent: Some(b"torrent".to_vec()),
            origin: Some(PathBuf::from("a.torrent")),
            requested: Some(vec![0, 2]),
        }
    }

    /// Writes a job in any state straight to disk, as a worker that was killed would leave it.
    pub fn plant(state_dir: &Path, new: NewJob, state: JobState, files: Vec<JobFile>) -> String {
        let mut queue = Queue::open(state_dir).expect("open");
        let id = queue.add(new, |_| false).expect("add");
        let index = queue.position(&id).expect("position");
        queue.jobs[index].state = state;
        queue.jobs[index].files = files;
        queue.save().expect("save");
        id
    }

    #[test]
    fn only_listed_state_changes_are_allowed() {
        use JobState::*;
        let allowed = [
            (Queued, vec![Fetching, Failed, Cancelled]),
            (
                Fetching,
                vec![Queued, Downloading, Rejected, Failed, Cancelled],
            ),
            (Downloading, vec![Queued, Checking, Failed, Cancelled]),
            (Checking, vec![Done, Held, Rejected, Failed]),
            (Held, vec![Done, Checking]),
            (Done, vec![]),
            (Rejected, vec![]),
            (Failed, vec![]),
            (Cancelled, vec![]),
        ];
        for (from, targets) in allowed {
            for to in ALL_STATES.into_iter().filter(|to| *to != from) {
                let dir = tempfile::tempdir().expect("temp dir");
                let mut queue = Queue::open(dir.path()).expect("open");
                let id = queue.add(new_job("a"), |_| false).expect("add");
                queue.jobs[0].state = from;
                let changed = queue.change(&id, |job| job.state = to);
                assert_eq!(changed.is_ok(), targets.contains(&to), "{from} to {to}");
                let expected = if changed.is_ok() { to } else { from };
                assert_eq!(queue.jobs[0].state, expected);
            }
        }
    }

    #[test]
    fn jobs_survive_a_restart_unchanged() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = |index, state| JobFile {
            index,
            path: vec!["Season 1".to_owned(), format!("e{index}.mkv")],
            size: 7,
            state,
        };
        let path = dir.path().join("out");
        let files = vec![
            file(0, FileState::Pending),
            file(1, FileState::Clean { path: path.clone() }),
            file(
                2,
                FileState::Held {
                    reason: HeldReason::TypeMismatch,
                    detail: "looks like pebin".to_owned(),
                },
            ),
            file(3, FileState::Released { path }),
        ];
        let id = plant(dir.path(), new_job("a"), JobState::Held, files);

        let mut queue = Queue::open(dir.path()).expect("open");
        queue
            .change(&id, |job| job.detail = Some("note".to_owned()))
            .expect("change");
        let reopened = Queue::open(dir.path()).expect("reopen");
        assert_eq!(reopened.jobs(), queue.jobs());
        assert_eq!(
            reopened.torrent(&id).expect("read").as_deref(),
            Some(&b"torrent"[..])
        );

        queue.remove(&id).expect("remove");
        let reopened = Queue::open(dir.path()).expect("reopen");
        assert!(reopened.jobs().is_empty());
        assert_eq!(reopened.torrent(&id).expect("read"), None);
    }

    #[test]
    fn jobs_saved_by_an_older_version_still_load() {
        let dir = tempfile::tempdir().expect("temp dir");
        plant(dir.path(), new_job("a"), JobState::Done, Vec::new());
        let saved = fs::read(jobs_file(dir.path())).expect("read");
        let mut jobs: serde_json::Value = serde_json::from_slice(&saved).expect("parse");
        let job = jobs[0].as_object_mut().expect("job");
        assert!(job.remove("origin").is_some());
        assert!(job.remove("paused").is_some());
        assert!(job.remove("reached").is_some());
        assert!(job.remove("web").is_some());
        fs::write(jobs_file(dir.path()), jobs.to_string()).expect("write");
        let queue = Queue::open(dir.path()).expect("open");
        assert_eq!(queue.jobs()[0].origin, None);
        assert_eq!(queue.jobs()[0].paused, None);
        assert_eq!(queue.jobs()[0].reached, None);
        assert_eq!(queue.jobs()[0].web, None);
    }

    #[test]
    fn a_job_that_is_complete_or_ended_is_no_longer_paused() {
        for to in ALL_STATES {
            let dir = tempfile::tempdir().expect("temp dir");
            let mut queue = Queue::open(dir.path()).expect("open");
            let id = queue.add(new_job("a"), |_| false).expect("add");
            queue.jobs[0].state = JobState::Downloading;
            queue
                .change(&id, |job| job.paused = Some(PauseReason::DiskFull))
                .expect("pause");
            if queue.change(&id, |job| job.state = to).is_ok() {
                let stays = matches!(to, JobState::Queued | JobState::Downloading);
                assert_eq!(queue.jobs[0].paused.is_some(), stays, "{to}");
                let reopened = Queue::open(dir.path()).expect("reopen");
                assert_eq!(reopened.jobs()[0].paused, queue.jobs[0].paused);
            }
        }
    }

    #[test]
    fn interrupted_downloads_go_back_in_line_and_other_states_stay() {
        let dir = tempfile::tempdir().expect("temp dir");
        for state in ALL_STATES {
            plant(dir.path(), new_job(&state.to_string()), state, Vec::new());
        }
        let queue = Queue::open(dir.path()).expect("open");
        for (job, before) in queue.jobs().iter().zip(ALL_STATES) {
            let expected = match before {
                JobState::Fetching | JobState::Downloading => JobState::Queued,
                other => other,
            };
            assert_eq!(job.state, expected, "{before}");
        }
    }

    #[test]
    fn a_torrent_can_be_added_again_only_after_its_job_ended() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut queue = Queue::open(dir.path()).expect("open");
        let first = queue.add(new_job("a"), |_| false).expect("add");
        let error = queue.add(new_job("a"), |_| false).expect_err("duplicate");
        assert!(matches!(error, QueueError::Duplicate(id) if id == first));
        queue
            .change(&first, |job| job.state = JobState::Cancelled)
            .expect("cancel");
        queue.add(new_job("a"), |_| false).expect("add again");
    }

    #[test]
    fn a_damaged_queue_file_is_an_error_and_is_kept() {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::write(jobs_file(dir.path()), "[{").expect("write");
        assert!(Queue::open(dir.path()).is_err());
        assert_eq!(
            fs::read_to_string(jobs_file(dir.path())).expect("read"),
            "[{"
        );
    }

    #[test]
    fn a_change_that_cannot_be_saved_is_undone() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut queue = Queue::open(dir.path()).expect("open");
        let id = queue.add(new_job("a"), |_| false).expect("add");
        // A folder in the way of the temporary file.
        fs::create_dir(dir.path().join("jobs.tmp")).expect("block");
        let changed = queue.change(&id, |job| job.state = JobState::Fetching);
        assert!(matches!(changed, Err(QueueError::Save(_))));
        assert_eq!(queue.jobs()[0].state, JobState::Queued);
    }
}
