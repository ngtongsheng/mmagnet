//! Downloads one file from an https link into quarantine. The link and all that its server says can come from
//! anybody, and the link can hold a private key: no message here quotes it or the server's words, only the host.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use percent_encoding::percent_decode;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_DISPOSITION, CONTENT_ENCODING};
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

/// A server's answer to the question for a file, before its content is read.
struct Answer {
    /// The link as it was asked for.
    link: Url,
    response: Response,
    size: u64,
}

impl<S: Scanner + 'static> Worker<S> {
    pub(super) async fn preview_web(&self, link: &str) -> Result<WebPreview, Failure> {
        let line = self.torrents.line();
        let answer = tokio::select! {
            // First, so that a held line asks nobody.
            biased;
            () = line.refused() => Err(failed(line.held().unwrap_or(NETWORK_HELD))),
            answer = self.ask(&line, link) => answer,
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

    /// The caller drops this once the line is refused.
    async fn ask(&self, line: &Line, link: &str) -> Result<Answer, Failure> {
        let rules = self.links;
        let link = self.web_url(link, line.route()).map_err(refused)?;
        let host = link.host_str().unwrap_or_default().to_owned();
        // One of its own, so that its connections end with this download.
        let client = http::file_client(rules.address, line.route(), rules.https_only)
            .map_err(|_| failed("cannot build the HTTP client"))?;
        let asking = client
            .get(link.clone())
            .header(ACCEPT_ENCODING, "identity")
            .send();
        let response = tokio::time::timeout(rules.patience, asking)
            .await
            .map_err(|_| failed(format!("{host} took too long to answer")))?
            .map_err(|e| {
                failed(if e.is_redirect() {
                    format!("{host} redirected to a place that may not be used")
                } else {
                    format!("cannot reach {host}")
                })
            })?;
        if response.status() != StatusCode::OK {
            let status = response.status().as_u16();
            return Err(failed(format!("{host} answered with status {status}")));
        }
        let encodings = response.headers().get_all(CONTENT_ENCODING);
        if encodings.iter().any(|encoding| encoding != "identity") {
            return Err(refused(format!("{host} sends the file only compressed")));
        }
        // Without it, an answer that was cut off would look complete.
        let size = response
            .content_length()
            .ok_or_else(|| refused(format!("{host} does not say how large the file is")))?;
        Ok(Answer {
            link,
            response,
            size,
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

        let answer = self
            .ask(line, &web.url)
            .await
            .map_err(|failure| Ending::failed(failure.message))?;
        if answer.size != size {
            return Err(Ending::failed(format!(
                "the file has changed: it has {} bytes now, not {size}",
                answer.size
            )));
        }
        let folder = self.files_dir(id);
        self.prepare_folder(&folder, [size].into_iter())
            .map_err(|e| Ending::failed(format!("{e:#}")))?;
        if !self.advance(id, |job| job.state = JobState::Downloading) {
            return Err(ended());
        }
        let (path, file) = block_in_place(|| create_file(&self.job_dir(id), &folder, &name))
            .map_err(|e| Ending::failed(format!("cannot create the file: {e}")))?;

        let received = AtomicU64::new(0);
        tokio::select! {
            result = receive(line, answer, file, &received) => result.map_err(Ending::failed)?,
            never = self.watch(id, size, &received) => match never {},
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

    /// Reports how the download goes, until it is dropped.
    async fn watch(&self, id: &str, size: u64, received: &AtomicU64) -> std::convert::Infallible {
        let mut tick = tokio::time::interval(PROGRESS_INTERVAL);
        let mut last_byte = Instant::now();
        let mut samples = std::collections::VecDeque::from([(last_byte, 0)]);
        loop {
            tick.tick().await;
            let (now, done) = (Instant::now(), received.load(Ordering::Relaxed));
            if samples.back().is_some_and(|&(_, before)| before != done) {
                last_byte = now;
            }
            samples.push_back((now, done));
            if samples.len() > SPEED_SAMPLES {
                samples.pop_front();
            }
            let speed = samples.front().map_or(0, |&(then, before)| {
                let millis = now.duration_since(then).as_millis().max(1);
                u64::try_from(u128::from(done - before) * 1000 / millis).unwrap_or(u64::MAX)
            });
            let silent = last_byte.elapsed();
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

/// Writes the content to the file, and fails unless it has exactly the size that the answer said. All writing is done
/// on the caller's task: once this is dropped, nothing writes to the file or holds it.
async fn receive(
    line: &Line,
    mut answer: Answer,
    mut file: File,
    received: &AtomicU64,
) -> Result<(), String> {
    let cannot_write = |e: io::Error| format!("cannot write the file: {e}");
    let mut done = 0;
    while let Some(content) = answer
        .response
        .chunk()
        .await
        .map_err(|_| "the connection to the server broke off")?
    {
        let mut rest = &content[..];
        while !rest.is_empty() {
            #[cfg(test)]
            if let Some(error) = line.take_write_error() {
                return Err(error);
            }
            let admitted = line.admit(rest.len()).await.map_err(|e| format!("{e:#}"))?;
            let (piece, later) = rest.split_at(admitted);
            done += piece.len() as u64;
            if done > answer.size {
                return Err("the server sent more than the file's size".to_owned());
            }
            block_in_place(|| file.write_all(piece)).map_err(cannot_write)?;
            received.store(done, Ordering::Relaxed);
            rest = later;
        }
    }
    if done < answer.size {
        return Err("the server sent less than the file's size".to_owned());
    }
    // No piece hashes would show after a power cut that the end is missing.
    block_in_place(|| file.sync_all()).map_err(cannot_write)
}

/// Can be dropped between two pieces.
async fn hash(path: &Path) -> io::Result<String> {
    let mut hashing = block_in_place(|| Hashing::open(path))?;
    while block_in_place(|| hashing.read_piece())? {
        tokio::task::yield_now().await;
    }
    hashing.finish()
}

/// Empties a file that is there already. Neither it nor a folder of the job may be a link.
fn create_file(job_dir: &Path, folder: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    refuse_reparse_point(job_dir)?;
    refuse_reparse_point(folder)?;
    let path = folder.join(name);
    match refuse_reparse_point(&path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let file = File::create(&path)?;
    Ok((path, file))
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
