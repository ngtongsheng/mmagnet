//! Keeps a panic inside the request or job that caused it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::task::Poll;

pub const FAILED_ON_TORRENT: &str = "rsmagnet failed on this torrent: internal error";
pub const FAILED_ON_REQUEST: &str = "rsmagnet failed on this request: internal error";

#[derive(Debug, PartialEq, Eq)]
pub struct Panicked;

/// Runs a future to its end or to its first panic. The caller must not rely on anything that the
/// future left half done.
pub async fn contain<T>(future: impl Future<Output = T>) -> Result<T, Panicked> {
    let mut future = pin!(future);
    std::future::poll_fn(|context| {
        match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(context))) {
            Ok(poll) => poll.map(Ok),
            Err(_) => Poll::Ready(Err(Panicked)),
        }
    })
    .await
}
