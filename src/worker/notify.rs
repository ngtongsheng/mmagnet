//! Tells the user through Windows what happened while they were not looking: a job ended, a full
//! disk paused one, or the VPN lock stopped downloads. A notification only informs, and a failure
//! to show one changes nothing.

use std::fs;
#[cfg(windows)]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::queue::{FileState, Job, JobState, PauseReason};
use super::{Worker, lock};
#[cfg(windows)]
use crate::config::Location;
use crate::gate::scanner::Scanner;
use crate::text::printable;

/// Windows refuses large notifications.
const MAX_NAME_CHARS: usize = 80;
const MAX_REASON_CHARS: usize = 200;
/// A flapping adapter must not flood the user.
const VPN_QUIET_TIME: Duration = Duration::from_secs(5 * 60);
/// The last line of a held job's notification, unless a click opens it in the app.
const TO_DECIDE: &str = "open mmagnet to decide";
/// A file in the job's folder, so it lasts as long as the held files and survives a restart.
const HELD_BEFORE: &str = "held-before";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub title: String,
    /// Below the title. Windows shows two at most.
    pub lines: Vec<String>,
    /// The job it is about, if it is about one.
    pub job: Option<String>,
    /// That job has held files, which wait for the user.
    pub held: bool,
}

/// Where notifications go. Tests put in a stand-in.
#[derive(Clone)]
pub struct Notifier(pub Arc<dyn Fn(Notification) + Send + Sync>);

impl Notifier {
    /// Shows nothing on Linux, nor in an install that `MMAGNET_HOME` moved: tests and temporary
    /// installs must neither notify nor touch the registry.
    pub fn this_pc() -> Self {
        #[cfg(windows)]
        if matches!(Location::find(), Ok(Location { home: None, .. })) {
            // The worker has nowhere to report a failure, and no job depends on the outcome.
            return Self(Arc::new(|notification| {
                let _ = toast::show(&notification, crate::desktop_app::installed());
            }));
        }
        Self(Arc::new(|_| {}))
    }
}

#[cfg(windows)]
pub(super) mod toast {
    use std::path::Path;
    use std::process::Command;

    use anyhow::Context;
    use tauri_winrt_notification::Toast;

    use super::{Notification, PathBuf, TO_DECIDE};
    use crate::registry::set_value;

    /// Our own, so Windows can turn these notifications off.
    const APP_ID: &str = "mmagnet";
    /// Who Windows says they are from.
    const SENDER: &str = "Magnet";

    /// The picture Windows shows with a notification: the one the install puts beside the app at `app`.
    pub(in crate::worker) fn picture_beside(app: &Path) -> Option<PathBuf> {
        let picture = app.with_extension("png");
        picture.is_file().then_some(picture)
    }

    /// What a click on a notification starts: a program and its arguments.
    pub(in crate::worker) type Click = (PathBuf, [String; 2]);

    /// The lines Windows shows and what a click starts, with the installed app at `app`. Only a notification about a
    /// job can be clicked, and only with the app.
    pub(in crate::worker) fn on_screen(
        notification: &Notification,
        app: Option<PathBuf>,
    ) -> (Vec<String>, Option<Click>) {
        let mut lines = notification.lines.clone();
        let click = app
            .zip(notification.job.clone())
            .map(|(app, job)| (app, ["show".to_owned(), job]));
        if click.is_some() && notification.held {
            for line in lines.iter_mut().filter(|line| *line == TO_DECIDE) {
                "Click to see why".clone_into(line);
            }
        }
        (lines, click)
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "a click starts mmagnet's own app, whose window is meant to show"
    )]
    pub(in crate::worker) fn show(
        notification: &Notification,
        app: Option<PathBuf>,
    ) -> anyhow::Result<()> {
        let picture = app.as_deref().and_then(picture_beside);
        register(picture.as_deref()).context("cannot register mmagnet for notifications")?;
        let (lines, click) = on_screen(notification, app);
        let mut toast = Toast::new(APP_ID).title(&notification.title);
        let mut lines = lines.iter();
        if let Some(line) = lines.next() {
            toast = toast.text1(line);
        }
        if let Some(line) = lines.next() {
            toast = toast.text2(line);
        }
        if let Some((program, arguments)) = click {
            // Windows calls this only while this process lives.
            toast = toast.on_activated(move |_| {
                // The worker has nowhere to report a failure.
                let _ = Command::new(&program).args(&arguments).spawn();
                Ok(())
            });
        }
        toast.show().context("cannot show the notification")
    }

    /// Windows drops the notifications of an unknown app id without a word.
    fn register(picture: Option<&Path>) -> std::io::Result<()> {
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
        set_value(&key, Some("DisplayName"), SENDER)?;
        // A path that is not Unicode cannot be handed to reg.exe: the notification then has no picture.
        if let Some(picture) = picture.and_then(Path::to_str) {
            set_value(&key, Some("IconUri"), picture)?;
        }
        Ok(())
    }
}

pub(super) struct Notices {
    notifier: Notifier,
    last_vpn_loss: Mutex<Option<Instant>>,
}

impl Notices {
    pub(super) fn new(notifier: Notifier) -> Self {
        Self {
            notifier,
            last_vpn_loss: Mutex::new(None),
        }
    }

    /// The VPN lock has just stopped running downloads, for this reason.
    pub(super) fn vpn_lost(&self, reason: &str, now: Instant) {
        if is_due(&mut lock(&self.last_vpn_loss), now) {
            self.send(Notification {
                title: "Downloads stopped by the VPN lock".to_owned(),
                lines: vec![short(reason, MAX_REASON_CHARS)],
                job: None,
                held: false,
            });
        }
    }

    /// Returns at once: Windows may take a while.
    fn send(&self, notification: Notification) {
        let notify = self.notifier.0.clone();
        tokio::task::spawn_blocking(move || notify(notification));
    }
}

fn is_due(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|last| now.saturating_duration_since(last) < VPN_QUIET_TIME) {
        return false;
    }
    *last = Some(now);
    true
}

impl<S: Scanner + 'static> Worker<S> {
    /// Tells the user if this change of a job ended it, or paused it for a full disk.
    pub(super) fn announce(&self, was: &Job, job: &Job) {
        if job.paused == Some(PauseReason::DiskFull) && was.paused != job.paused {
            self.tell(job, "Download paused: the disk is full", None);
        } else if !was.state.is_final() {
            self.announce_end(job);
        }
    }

    /// Says nothing about a job that has not ended, or that the user cancelled.
    pub(super) fn announce_end(&self, job: &Job) {
        match job.state {
            JobState::Done => self.tell(job, "Download complete", None),
            JobState::Held if !self.was_held(&job.id) => {
                let is_held = |state: &FileState| matches!(state, FileState::Held { .. });
                let held = job.files.iter().filter(|file| is_held(&file.state)).count();
                let files = if held == 1 { "file" } else { "files" };
                let title = format!("{held} {files} held back");
                self.tell(job, &title, Some(TO_DECIDE));
            }
            JobState::Failed => self.tell(job, "Download failed", job.detail.as_deref()),
            JobState::Rejected => self.tell(job, "Download rejected", job.detail.as_deref()),
            _ => {}
        }
    }

    fn tell(&self, job: &Job, title: &str, reason: Option<&str>) {
        let name = job.name.as_deref().map(|name| short(name, MAX_NAME_CHARS));
        let name = name.filter(|name| !name.is_empty());
        let mut lines = vec![name.unwrap_or_else(|| format!("job {}", job.id))];
        lines.extend(reason.map(|reason| short(reason, MAX_REASON_CHARS)));
        self.notices.send(Notification {
            title: title.to_owned(),
            lines,
            job: Some(job.id.clone()),
            held: job.state == JobState::Held,
        });
    }

    /// For a job that gets its held files checked again: the user has heard of them already.
    pub(super) fn remember_held(&self, id: &str) {
        // Without the file the user is told once more, which is no reason to skip the check.
        let _ = fs::write(self.job_dir(id).join(HELD_BEFORE), []);
    }

    fn was_held(&self, id: &str) -> bool {
        self.job_dir(id).join(HELD_BEFORE).exists()
    }
}

/// One line of readable text with at most `limit` characters and an ellipsis.
fn short(text: &str, limit: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut line = printable(&line);
    if let Some((end, _)) = line.char_indices().nth(limit) {
        line.truncate(end);
        line.push('…');
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_network_is_news_once_in_five_minutes() {
        let start = Instant::now();
        let mut last = None;
        let after = |seconds| start + Duration::from_secs(seconds);
        assert!(is_due(&mut last, start));
        assert!(!is_due(&mut last, after(1)));
        assert!(!is_due(&mut last, after(299)));
        assert!(is_due(&mut last, after(300)));
        assert!(!is_due(&mut last, after(599)));
        assert!(is_due(&mut last, after(600)));
    }
}
