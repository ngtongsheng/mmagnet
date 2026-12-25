//! Downloads one file from an https link into quarantine. The link and all that its server says can come from
//! anybody, and the link can hold a private key: no message here quotes it or the server's words, only the host.

use std::fs::{self, File};
use std::io::{self, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode;
use reqwest::header::{
    ACCEPT_ENCODING, CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_RANGE, ETAG, IF_RANGE,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Response, StatusCode, Url};
use tokio::task::block_in_place;

use super::held_hash::Hashing;
use super::ipc::{Failure, FailureKind, Progress, WebPreview};
use super::queue::{Job, JobState, WebSource};
use super::route::Route;
use super::stall::Activity;
use super::torrent::{Line, PROGRESS_INTERVAL};
use super::{Ending, Worker, http, lock};
use crate::gate::refuse_reparse_point;
use crate::gate::scanner::Scanner;
use crate::pasted;
use crate::safety::allowlist::{FileClass, classify};
use crate::safety::paths::{EntryKind, TorrentEntry, check_paths};

const NETWORK_HELD: &str = "all traffic is held";
/// The speed shown is that of the last five seconds.
const SPEED_SAMPLES: usize = 10;
/// What lies before such a boundary is on the disk before a byte is written past it.
const BLOCK: u64 = 16 << 20;
/// The waits before the next try, in thirtieths of `stall_limit`: seconds with the real one.
const RETRY_WAITS: [u32; 4] = [2, 5, 15, 30];

/// A server's answer to the question for a file, before its content is read.
struct Answer {
    /// The link as it was asked for.
    link: Url,
    response: Response,
    /// Of the whole file.
    size: u64,
    /// Where in the file the content begins.
    start: u64,
}

/// What the user agreed to, and how far its download is.
struct Download<'a> {
    id: &'a str,
    link: &'a str,
    name: &'a str,
    size: u64,
    /// Bytes of the file that are on disk.
    received: AtomicU64,
    /// The last try broke off, and no byte came since.
    broken: AtomicBool,
    /// Content has been asked for and answered at least once.
    answered: AtomicBool,
}

/// Why a try got no file.
struct Miss {
    failure: Failure,
    /// Another try can go better.
    passing: bool,
}

impl From<Failure> for Miss {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            passing: false,
        }
    }
}

/// A lost connection, a silent or a busy server.
fn passing(problem: impl ToString) -> Miss {
    Miss {
        failure: failed(problem),
        passing: true,
    }
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn preview_web(&self, link: &str) -> Result<WebPreview, Failure> {
        let line = self.torrents.line();
        let answer = tokio::select! {
            // First, so that a held line asks nobody.
            biased;
            () = line.refused() => Err(failed(line.held().unwrap_or(NETWORK_HELD))),
            answer = self.ask(&line, link, None) => answer.map_err(|miss| miss.failure),
        }?;
        let name = file_name(&answer)
            .ok_or_else(|| refused("neither the link nor the server gives a usable file name"))?;
        Ok(WebPreview {
            allowlisted: classify(&name, &self.config.allowlist) == FileClass::Allowlisted,
            name,
            size: answer.size,
        })
    }

    /// Asks nobody. The user has agreed to exactly this name and size.
    pub(super) fn add_web(
        self: &std::sync::Arc<Self>,
        link: &str,
        name: String,
        size: u64,
        sha256: Option<String>,
    ) -> Result<String, Failure> {
        let line = self.torrents.line();
        let url = self.web_url(link, line.route()).map_err(refused)?;
        let sha256 = sha256
            .map(|hash| pasted::sha256(&hash).ok_or_else(|| refused("that is not a SHA-256")))
            .transpose()?;
        check_paths(&name, &[entry(&name)]).map_err(refused)?;
        let web = WebSource {
            url: url.into(),
            sha256,
            validator: None,
        };
        let id = lock(&self.queue).add_web(web, name, size, |id| {
            // Unreadable counts as taken.
            self.job_dir(id).try_exists().unwrap_or(true)
        })?;
        self.start_transfers();
        Ok(id)
    }

    fn web_url(&self, link: &str, route: Option<&Route>) -> Result<Url, &'static str> {
        let mut url = self.links.permitted(link, route)?;
        let path = percent_decode(url.path().as_bytes()).collect::<Vec<u8>>();
        if path.to_ascii_lowercase().ends_with(b".torrent") {
            return Err("a link to a .torrent file is no web download");
        }
        // Never sent, so two links that differ only here are the same.
        url.set_fragment(None);
        Ok(url)
    }

    /// Asks for the file from byte `from.0` on, if it is still the one of the validator `from.1`.
    /// The caller drops this once the line is refused.
    async fn ask(
        &self,
        line: &Line,
        link: &str,
        from: Option<(u64, &str)>,
    ) -> Result<Answer, Miss> {
        let rules = self.links;
        let link = self.web_url(link, line.route()).map_err(refused)?;
        let host = link.host_str().unwrap_or_default().to_owned();
        // One of its own, so that its connections end with this download.
        let client = http::file_client(rules.address, line.route(), rules.https_only)
            .map_err(|_| failed("cannot build the HTTP client"))?;
        let mut asking = client.get(link.clone()).header(ACCEPT_ENCODING, "identity");
        if let Some((at, validator)) = from {
            asking = asking
                .header(RANGE, format!("bytes={at}-"))
                .header(IF_RANGE, validator);
        }
        let response = tokio::time::timeout(rules.patience, asking.send())
            .await
            .map_err(|_| passing(format!("{host} took too long to answer")))?
            .map_err(|e| {
                if e.is_redirect() {
                    let told = format!("{host} redirected to a place that may not be used");
                    failed(told).into()
                } else {
                    passing(format!("cannot reach {host}"))
                }
            })?;
        let status = response.status();
        let start = match (status, from) {
            (StatusCode::OK, _) => 0,
            (StatusCode::PARTIAL_CONTENT, Some((at, _))) => at,
            _ => {
                let told = format!("{host} answered with status {}", status.as_u16());
                let later = status.is_server_error()
                    || status == StatusCode::REQUEST_TIMEOUT
                    || status == StatusCode::TOO_MANY_REQUESTS;
                return Err(if later {
                    passing(told)
                } else {
                    failed(told).into()
                });
            }
        };
        let encodings = response.headers().get_all(CONTENT_ENCODING);
        if encodings.iter().any(|encoding| encoding != "identity") {
            return Err(refused(format!("{host} sends the file only compressed")).into());
        }
        // Without it, an answer that was cut off would look complete.
        let size = if status == StatusCode::OK {
            response
                .content_length()
                .ok_or_else(|| refused(format!("{host} does not say how large the file is")))?
        } else {
            range_total(&response, start)
                .ok_or_else(|| failed(format!("{host} sends another part than was asked for")))?
        };
        Ok(Answer {
            link,
            response,
            size,
            start,
        })
    }

    /// Returns with the choice of files locked, as for a torrent.
    pub(super) async fn download_web(
        &self,
        line: &Line,
        job: &Job,
        web: &WebSource,
    ) -> Result<tokio::sync::MutexGuard<'_, ()>, Ending> {
        tokio::select! {
            // First, so that nothing is asked or written once the network is held.
            biased;
            () = line.refused() => Err(Ending::failed(NETWORK_HELD)),
            done = self.get_web(line, job, web) => done,
        }?;
        Ok(self.selection.lock().await)
    }

    async fn get_web(&self, line: &Line, job: &Job, web: &WebSource) -> Result<(), Ending> {
        let id = job.id.as_str();
        // A failed change means the job was cancelled or cannot be saved; either way it has ended.
        let ended = || Ending::failed("the job has already ended");
        if !self.advance(id, |job| job.state = JobState::Fetching) {
            return Err(ended());
        }
        let silent = Duration::ZERO;
        self.report(id, None, Activity::Web { silent });
        // The queue was read back from disk, so the name is checked again.
        let (name, entries) = self.contents(id)?;
        check_paths(&name, &entries).map_err(Ending::rejected)?;
        let size = job.files.iter().map(|file| file.size).sum();

        let path = self.files_dir(id).join(&name);
        let kept = web.validator.as_ref().map_or(0, |_| resume_point(&path));
        let download = Download {
            id,
            link: &web.url,
            name: &name,
            size,
            received: AtomicU64::new(kept),
            broken: AtomicBool::new(false),
            answered: AtomicBool::new(false),
        };
        tokio::select! {
            result = self.fetch_web(line, &download, web.validator.clone()) => result?,
            never = self.watch(&download) => match never {},
        }
        if let Some(expected) = &web.sha256 {
            self.report(id, Some(progress(size, size, 0)), Activity::CheckingFiles);
            let actual = hash(&path)
                .await
                .map_err(|e| Ending::failed(format!("cannot read the file: {e}")))?;
            if actual != *expected {
                return Err(Ending::failed(format!(
                    "the file is not the expected one: its SHA-256 is {actual}, not {expected}"
                )));
            }
        }
        Ok(())
    }

    /// Tries until the file is there, or until something is wrong that another try cannot mend.
    async fn fetch_web(
        &self,
        line: &Line,
        download: &Download<'_>,
        mut validator: Option<String>,
    ) -> Result<(), Ending> {
        let mut waits = RETRY_WAITS.into_iter();
        let mut wait = 0;
        loop {
            let tried = self.attempt(line, download, &mut validator).await;
            let Err(miss) = tried else { return Ok(()) };
            // Without its network the job goes back in line.
            if !miss.passing || self.has_lost_network(line).await {
                return Err(Ending::failed(miss.failure.message));
            }
            download.broken.store(true, Ordering::Relaxed);
            wait = waits.next().unwrap_or(wait);
            tokio::time::sleep(self.stall_limit * wait / 30).await;
        }
    }

    /// One question and as much of the file as its answer brings.
    async fn attempt(
        &self,
        line: &Line,
        download: &Download<'_>,
        validator: &mut Option<String>,
    ) -> Result<(), Miss> {
        let &Download {
            id,
            name,
            size,
            link,
            ..
        } = download;
        let folder = self.files_dir(id);
        // Without a validator nothing tells whether the file on the server is still the same.
        let from = validator
            .as_deref()
            .map(|validator| (resume_point(&folder.join(name)), validator))
            .filter(|&(at, _)| at > 0);
        let answer = self.ask(line, link, from).await?;
        if answer.size != size {
            let told = format!(
                "the file has changed: it has {} bytes now, not {size}",
                answer.size
            );
            return Err(failed(told).into());
        }
        self.prepare_folder(&folder, [size].into_iter())
            .map_err(|e| failed(format!("{e:#}")))?;
        let ended = || failed("the job has already ended");
        if !self.advance(id, |job| job.state = JobState::Downloading) {
            return Err(ended().into());
        }
        let start = answer.start;
        let file = block_in_place(|| open_file(&self.job_dir(id), &folder, name, start))
            .map_err(|e| failed(format!("cannot create the file: {e}")))?;
        download.received.store(start, Ordering::Relaxed);
        // Saved only once the file is empty, so bytes of two versions never meet.
        if start == 0 {
            *validator = validator_of(&answer.response);
            let saved = self.advance(id, |job| {
                if let Some(web) = &mut job.web {
                    web.validator.clone_from(validator);
                }
            });
            if !saved {
                return Err(ended().into());
            }
        }
        download.answered.store(true, Ordering::Relaxed);
        receive(line, answer, file, download, self.stall_limit).await
    }

    /// Reports how the download goes, until it is dropped.
    async fn watch(&self, download: &Download<'_>) -> std::convert::Infallible {
        let &Download {
            id,
            size,
            ref received,
            ref broken,
            ref answered,
            ..
        } = download;
        let mut tick = tokio::time::interval(PROGRESS_INTERVAL);
        let mut last_byte = Instant::now();
        let mut samples =
            std::collections::VecDeque::from([(last_byte, received.load(Ordering::Relaxed))]);
        loop {
            tick.tick().await;
            let (now, done) = (Instant::now(), received.load(Ordering::Relaxed));
            // Until the first answer, the wait has its own limit and is no silence of the content.
            if !answered.load(Ordering::Relaxed)
                || samples.back().is_some_and(|&(_, before)| before != done)
            {
                last_byte = now;
            }
            samples.push_back((now, done));
            if samples.len() > SPEED_SAMPLES {
                samples.pop_front();
            }
            let speed = samples.front().map_or(0, |&(then, before)| {
                let millis = now.duration_since(then).as_millis().max(1);
                u64::try_from(u128::from(done.saturating_sub(before)) * 1000 / millis)
                    .unwrap_or(u64::MAX)
            });
            let mut silent = last_byte.elapsed();
            // Between two tries the server counts as silent at once.
            if broken.load(Ordering::Relaxed) {
                silent = silent.max(self.stall_limit);
            }
            self.report(
                id,
                Some(progress(done, size, speed)),
                Activity::Web { silent },
            );
        }
    }
}

fn progress(done_bytes: u64, total_bytes: u64, bytes_per_second: u64) -> Progress {
    Progress {
        done_bytes,
        total_bytes,
        bytes_per_second,
        upload_bytes_per_second: 0,
    }
}

/// Writes the content to the file, and fails unless the file then has exactly the size that the answer said. All
/// writing is done on the caller's task: once this is dropped, nothing writes to the file or holds it.
async fn receive(
    line: &Line,
    mut answer: Answer,
    mut file: File,
    download: &Download<'_>,
    patience: Duration,
) -> Result<(), Miss> {
    let cannot_write = |e: io::Error| failed(format!("cannot write the file: {e}"));
    let broke_off = || passing("the connection to the server broke off");
    let mut done = answer.start;
    // Waiting for the limit is outside of this, so it is no silence.
    while let Some(content) = tokio::time::timeout(patience, answer.response.chunk())
        .await
        .map_err(|_| passing("the server sends nothing"))?
        .map_err(|_| broke_off())?
    {
        download.broken.store(false, Ordering::Relaxed);
        let mut rest = &content[..];
        while !rest.is_empty() {
            #[cfg(test)]
            if let Some(error) = line.take_write_error() {
                return Err(failed(error).into());
            }
            if done > 0 && done.is_multiple_of(BLOCK) {
                block_in_place(|| file.sync_data()).map_err(cannot_write)?;
            }
            let room = usize::try_from(BLOCK - done % BLOCK).unwrap_or(usize::MAX);
            let admitted = line
                .admit(rest.len().min(room))
                .await
                .map_err(|e| failed(format!("{e:#}")))?;
            let (piece, later) = rest.split_at(admitted);
            done += piece.len() as u64;
            if done > answer.size {
                return Err(failed("the server sent more than the file's size").into());
            }
            block_in_place(|| file.write_all(piece)).map_err(cannot_write)?;
            download.received.store(done, Ordering::Relaxed);
            rest = later;
        }
    }
    if done < answer.size {
        return Err(broke_off());
    }
    // No piece hashes would show after a power cut that the end is missing.
    block_in_place(|| file.sync_all()).map_err(cannot_write)?;
    Ok(())
}

/// Where a broken download goes on: what lies behind may not have reached the disk.
fn resume_point(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |file| file.len().saturating_sub(1) / BLOCK * BLOCK)
}

/// What tells one version of a file on the server from another. A weak `ETag` does not.
fn validator_of(response: &Response) -> Option<String> {
    let text = |name| response.headers().get(name)?.to_str().ok();
    text(ETAG)
        .filter(|tag| tag.starts_with('"'))
        .or_else(|| text(LAST_MODIFIED))
        .map(str::to_owned)
}

/// The size of the file, if the answer is its part from `start` to the end.
fn range_total(response: &Response, start: u64) -> Option<u64> {
    let range = response.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let (range, total) = range.strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = range.split_once('-')?;
    let total = total.parse::<u64>().ok()?;
    let fits = first.parse() == Ok(start) && last.parse() == Ok(total.checked_sub(1)?);
    fits.then_some(total)
}

/// Can be dropped between two pieces.
async fn hash(path: &Path) -> io::Result<String> {
    let mut hashing = block_in_place(|| Hashing::open(path))?;
    while block_in_place(|| hashing.read_piece())? {
        tokio::task::yield_now().await;
    }
    hashing.finish()
}

/// Keeps the first `keep` bytes of a file that is there already, and writes go after them. Neither it nor a folder
/// of the job may be a link.
fn open_file(job_dir: &Path, folder: &Path, name: &str, keep: u64) -> io::Result<File> {
    refuse_reparse_point(job_dir)?;
    refuse_reparse_point(folder)?;
    let path = folder.join(name);
    match refuse_reparse_point(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.set_len(keep)?;
    if keep == 0 {
        file.sync_all()?;
    }
    file.seek(SeekFrom::Start(keep))?;
    Ok(file)
}

fn entry(name: &str) -> TorrentEntry {
    TorrentEntry {
        path: vec![name.to_owned()],
        kind: EntryKind::File,
    }
}

/// The first usable name of: the server's own for the file, the link's and that of the last redirect.
fn file_name(answer: &Answer) -> Option<String> {
    let header = answer.response.headers().get(CONTENT_DISPOSITION);
    let header = header.and_then(|value| std::str::from_utf8(value.as_bytes()).ok());
    let mut names = header.map(disposition_names).unwrap_or_default();
    for url in [&answer.link, answer.response.url()] {
        names.extend(percent_decoded(url.path().as_bytes()));
    }
    names.into_iter().find_map(|name| {
        let name = name.rsplit(['/', '\\']).next()?;
        check_paths(name, &[entry(name)]).ok()?;
        Some(name.to_owned())
    })
}

/// `None` for anything but UTF-8.
fn percent_decoded(text: &[u8]) -> Option<String> {
    String::from_utf8(percent_decode(text).collect()).ok()
}

/// `filename*`, then `filename`, as far as they are there and can be read.
fn disposition_names(header: &str) -> Vec<String> {
    let (mut extended, mut plain) = (None, None);
    for (key, value) in parameters(header) {
        if key.eq_ignore_ascii_case("filename*") {
            // Character set, language and name, separated by '.
            let mut parts = value.splitn(3, '\'');
            if let (Some(charset), Some(_), Some(name)) = (parts.next(), parts.next(), parts.next())
                && charset.eq_ignore_ascii_case("utf-8")
            {
                extended = extended.or_else(|| percent_decoded(name.as_bytes()));
            }
        } else if key.eq_ignore_ascii_case("filename") {
            plain = plain.or(Some(value));
        }
    }
    extended.into_iter().chain(plain).collect()
}

/// The `key=value` parts of a header. A value in quotes can hold a semicolon.
fn parameters(header: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut part = String::new();
    let mut quoted = false;
    // Ends the last part too.
    let mut chars = header.chars().chain([';']).peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            // Some servers put a Windows path here, so not every backslash is an escape.
            '\\' if quoted => part.push(
                chars
                    .next_if(|next| matches!(next, '"' | '\\'))
                    .unwrap_or(c),
            ),
            ';' if !quoted || chars.peek().is_none() => {
                if let Some((key, value)) = part.split_once('=') {
                    found.push((key.trim().to_owned(), value.trim().to_owned()));
                }
                part.clear();
            }
            c => part.push(c),
        }
    }
    found
}

fn refused(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Refused, problem)
}

fn failed(problem: impl ToString) -> Failure {
    Failure::new(FailureKind::Failed, problem)
}

#[cfg(test)]
mod tests {
    use super::disposition_names;

    #[test]
    fn a_header_gives_its_names_in_order() {
        for (header, names) in [
            ("inline", &[][..]),
            ("attachment; filename=a.srt", &["a.srt"]),
            (r#"attachment; filename="a; b.srt"; x=1"#, &["a; b.srt"]),
            (r#"attachment; filename="a \"b\".srt""#, &[r#"a "b".srt"#]),
            (r#"attachment; filename="C:\dir\a.srt""#, &[r"C:\dir\a.srt"]),
            (
                "attachment; filename=plain.srt; FileName*=UTF-8''%c3%a9%20a.srt",
                &["é a.srt", "plain.srt"],
            ),
            (
                "attachment; filename*=UTF-8''%ff.srt; filename=a.srt",
                &["a.srt"],
            ),
            (r#"attachment; filename="never closed"#, &["never closed"]),
        ] {
            assert_eq!(disposition_names(header), names, "{header}");
        }
    }
}
