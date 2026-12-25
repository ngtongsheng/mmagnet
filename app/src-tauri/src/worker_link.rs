//! The window's connection to the background worker.

use std::io;
use std::sync::{Mutex, PoisonError};

use rsmagnet::worker::ipc::{Client, Reply, Request};

type Connect = Box<dyn Fn() -> io::Result<Client> + Send + Sync>;

/// One connection, kept between requests. It blocks, so use it off the main thread only.
///
/// Requests wait for each other, and the page asks for the queue every second. A request that can
/// take long, like a preview, must open its own connection with `rsmagnet::worker::connect`.
pub struct WorkerLink {
    connect: Connect,
    kept: Mutex<Option<Client>>,
}

impl WorkerLink {
    pub fn new(connect: impl Fn() -> io::Result<Client> + Send + Sync + 'static) -> Self {
        Self {
            connect: Box::new(connect),
            kept: Mutex::new(None),
        }
    }

    /// Sends the request over the kept connection. If that is broken, the worker has gone away since
    /// the last request, and the request is sent once more over a new connection. The old worker may
    /// have carried it out already.
    pub fn request(&self, request: &Request) -> io::Result<Reply> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken out, so a connection that fails is not kept.
        if let Some(mut client) = kept.take()
            && let Ok(reply) = client.request(request)
        {
            *kept = Some(client);
            return Ok(reply);
        }
        let mut client = (self.connect)()?;
        let reply = client.request(request)?;
        *kept = Some(client);
        Ok(reply)
    }
}
