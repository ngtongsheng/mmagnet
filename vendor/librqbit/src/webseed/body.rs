//! Reads the body of a web seed's answer in a task of its own, ahead of the worker that writes it to
//! disk and checks its pieces. A connection that nobody reads for that long stands still, and gets
//! going again slowly.

use std::{sync::Arc, time::Duration};

use bytes::Bytes;
use tokio::sync::{
    OwnedSemaphorePermit, Semaphore,
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
};

use super::worker::Failure;

/// How many bytes all web seeds of all torrents of a session together may have read ahead.
const MAX_READ_AHEAD: usize = 8 * 1024 * 1024;

/// One permit for each byte that is read ahead. A session has one of these.
#[derive(Clone)]
pub(crate) struct ReadAhead(Arc<Semaphore>);

impl Default for ReadAhead {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(MAX_READ_AHEAD)))
    }
}

/// Some bytes of the body. They count as read ahead until this is dropped.
pub(super) struct Part {
    pub bytes: Bytes,
    _permit: OwnedSemaphorePermit,
}

/// The first bytes of a body. Dropping it closes the connection if some are still missing.
pub(super) struct Body {
    parts: UnboundedReceiver<Result<Part, Failure>>,
}

impl Body {
    /// Starts to read `len` bytes. Waiting for the next ones takes at most `timeout`.
    pub fn read(
        response: reqwest::Response,
        len: u64,
        timeout: Duration,
        read_ahead: ReadAhead,
    ) -> Self {
        // Limited by `read_ahead`.
        let (tx, parts) = unbounded_channel();
        tokio::spawn(async move {
            tokio::select! {
                _ = tx.closed() => {}
                Err(failure) = read_parts(response, len, timeout, read_ahead, &tx) => {
                    let _ = tx.send(Err(failure));
                }
            }
        });
        Self { parts }
    }

    /// The next bytes, at least one. Must not be called again after a failure or the last byte.
    pub async fn next(&mut self) -> Result<Part, Failure> {
        self.parts.recv().await.unwrap_or_else(|| {
            Err(Failure::Local(anyhow::anyhow!(
                "bug: nobody reads the web seed's answer"
            )))
        })
    }
}

async fn read_parts(
    mut response: reqwest::Response,
    len: u64,
    timeout: Duration,
    ReadAhead(read_ahead): ReadAhead,
    parts: &UnboundedSender<Result<Part, Failure>>,
) -> Result<(), Failure> {
    let mut remaining = len;
    while remaining > 0 {
        let mut bytes = match tokio::time::timeout(timeout, response.chunk()).await {
            Err(_) => {
                return Err(Failure::transient(format!(
                    "no data in time, {remaining} bytes missing"
                )));
            }
            Ok(Err(e)) => return Err(Failure::transient(format!("{e:#}"))),
            Ok(Ok(None)) => {
                return Err(Failure::Unusable(format!(
                    "the body ended {remaining} bytes early"
                )));
            }
            Ok(Ok(Some(bytes))) => bytes,
        };
        // A whole-file answer goes on after the bytes asked for.
        bytes.truncate(usize::try_from(remaining).unwrap_or(usize::MAX));
        if bytes.is_empty() {
            continue;
        }
        remaining -= bytes.len() as u64;
        let permits = u32::try_from(bytes.len().min(MAX_READ_AHEAD)).unwrap_or(u32::MAX);
        let permit = read_ahead
            .clone()
            .acquire_many_owned(permits)
            .await
            .map_err(|e| Failure::Local(e.into()))?;
        let part = Part {
            bytes,
            _permit: permit,
        };
        if parts.send(Ok(part)).is_err() {
            break;
        }
    }
    Ok(())
}
