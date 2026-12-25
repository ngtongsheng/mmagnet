//! Keeps the PC awake while a download moves. The screen may still turn off. Only Windows.

use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;

use super::ipc::JobStatus;
use super::queue::JobState;

/// The PC stays awake until this is dropped.
pub type Hold = Box<dyn Any>;

/// Takes a hold on the PC; `None` if that is not possible here.
#[derive(Clone)]
pub struct Awake(pub Arc<dyn Fn() -> Option<Hold> + Send + Sync>);

impl Awake {
    pub fn this_pc() -> Self {
        Self(Arc::new(hold_this_pc))
    }

    /// Starts the one thread that takes and drops holds: Windows ties a hold to the thread that
    /// asked for it. It holds from a `true` to a `false`, and lets go when the sender is dropped.
    pub(super) fn holder(&self) -> Sender<bool> {
        let (orders, received) = mpsc::channel::<bool>();
        let take = self.0.clone();
        thread::spawn(move || {
            let mut hold = None;
            for wanted in received {
                if !wanted {
                    hold = None;
                } else if hold.is_none() {
                    hold = take();
                }
            }
        });
        orders
    }
}

#[cfg(windows)]
fn hold_this_pc() -> Option<Hold> {
    let held = keepawake::Builder::default()
        .idle(true)
        .reason("Downloading")
        .app_name("mmagnet")
        .create();
    // A PC that cannot be held awake still downloads, so a failure is no error of the download.
    held.ok().map(|held| Box::new(held) as Hold)
}

#[cfg(not(windows))]
fn hold_this_pc() -> Option<Hold> {
    None
}

/// Whether one of these jobs moves: it is fetched, downloaded or checked, and nothing holds it up.
/// A download without peers must not keep the PC on for days.
pub(super) fn any_moves(jobs: &[JobStatus]) -> bool {
    jobs.iter().any(|status| {
        matches!(
            status.job.state,
            JobState::Fetching | JobState::Downloading | JobState::Checking
        ) && status.job.paused.is_none()
            && status.waiting.is_none()
    })
}
