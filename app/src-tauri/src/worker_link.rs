//! The app's connections to the background worker. None is kept: each read of the queue and each command has its
//! own and closes it, because a worker whose program was replaced exits only at a moment without clients.

use std::io;

use mmagnet::config::Config;
use mmagnet::settings::running_worker;
use mmagnet::worker::ipc::{Client, FailureKind, Reply, Response};

const OLDER_WORKER: &str = "The running worker is an older version and cannot do this. It is replaced once no \
                            download is active.";

/// Connects to the worker. With `start`, calls `spawn` if none runs; without it, never starts one.
pub fn connect(
    config: &Config,
    start: bool,
    spawn: impl FnOnce() -> io::Result<()>,
) -> io::Result<Client> {
    if start {
        return Client::connect_or_start(config, spawn);
    }
    running_worker(config)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no background worker is running"))
}

/// What the worker answered to a command; the error is a sentence for the user. The app builds its
/// requests itself, so a worker that calls one invalid does not know it: it is an older version.
pub fn answered(reply: Reply) -> Result<Response, String> {
    reply.map_err(|failure| match failure.kind {
        FailureKind::Invalid => OLDER_WORKER.to_owned(),
        _ => failure.message,
    })
}

#[cfg(test)]
mod tests {
    use mmagnet::worker::ipc::Failure;

    use super::*;

    #[test]
    fn a_command_an_older_worker_does_not_know_says_so() {
        let failed = |kind| {
            answered(Err(Failure {
                kind,
                message: "the worker's words".to_owned(),
            }))
        };

        assert_eq!(
            failed(FailureKind::Invalid),
            Err("The running worker is an older version and cannot do this. It is replaced once no \
                 download is active."
                .to_owned())
        );
        assert_eq!(
            failed(FailureKind::Failed),
            Err("the worker's words".to_owned())
        );
    }
}
