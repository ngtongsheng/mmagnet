use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::Duration,
};

use backon::{BackoffBuilder, ExponentialBackoff, ExponentialBuilder};

#[derive(Default, Debug)]
pub(crate) struct PeerCountersAtomic {
    pub fetched_bytes: AtomicU64,
    pub uploaded_bytes: AtomicU64,
    pub total_time_connecting_ms: AtomicU64,
    pub incoming_connections: AtomicU32,
    pub outgoing_connection_attempts: AtomicU32,
    pub outgoing_connections: AtomicU32,
    pub errors: AtomicU32,
    pub fetched_chunks: AtomicU32,
    pub downloaded_and_checked_pieces: AtomicU32,
    pub downloaded_and_checked_bytes: AtomicU64,
    pub total_piece_download_ms: AtomicU64,
    pub times_stolen_from_me: AtomicU32,
    pub times_i_stole: AtomicU32,
}

impl PeerCountersAtomic {
    pub(crate) fn on_piece_completed(&self, piece_len: u64, elapsed: Duration) {
        #[allow(clippy::cast_possible_truncation)]
        let elapsed = elapsed.as_millis() as u64;
        self.total_piece_download_ms
            .fetch_add(elapsed, Ordering::Release);
        self.downloaded_and_checked_pieces
            .fetch_add(1, Ordering::Release);
        self.downloaded_and_checked_bytes
            .fetch_add(piece_len, Ordering::Relaxed);
    }

    pub(crate) fn average_piece_download_time(&self) -> Option<Duration> {
        let downloaded_pieces = self.downloaded_and_checked_pieces.load(Ordering::Acquire);
        let total_download_time = self.total_piece_download_ms.load(Ordering::Acquire);
        if total_download_time == 0 || downloaded_pieces == 0 {
            return None;
        }
        Some(Duration::from_millis(
            total_download_time / downloaded_pieces as u64,
        ))
    }
}

/// How long to wait before each new attempt. The jitter adds up to the same again.
fn backoff(worked: bool) -> ExponentialBackoff {
    let (factor, max_delay) = if worked {
        (2., Duration::from_secs(5 * 60))
    } else {
        (3., Duration::from_secs(3600))
    };
    ExponentialBuilder::new()
        .with_min_delay(Duration::from_secs(2))
        .with_factor(factor)
        .with_jitter()
        .with_max_delay(max_delay)
        .with_total_delay(Some(Duration::from_secs(86400)))
        .without_max_times()
        .build()
}

#[derive(Debug)]
pub(crate) struct PeerStats {
    pub counters: Arc<PeerCountersAtomic>,
    pub backoff: ExponentialBackoff,
    /// Whether it has ever sent us data.
    pub worked: bool,
}

impl Default for PeerStats {
    fn default() -> Self {
        Self {
            counters: Arc::new(Default::default()),
            backoff: backoff(false),
            worked: false,
        }
    }
}

impl PeerStats {
    /// The connection that just ended has brought data: the peer is tried again soon.
    pub fn on_worked(&mut self) {
        self.worked = true;
        self.backoff = backoff(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delays(stats: &mut PeerStats) -> Vec<Duration> {
        stats.backoff.by_ref().take(12).collect()
    }

    #[test]
    fn a_peer_that_worked_is_tried_again_sooner() {
        let within = |delay: Duration, seconds: u64| {
            (Duration::from_secs(seconds)..=Duration::from_secs(2 * seconds)).contains(&delay)
        };
        let mut stats = PeerStats::default();
        let failed = delays(&mut stats);
        assert!(within(failed[0], 2), "{failed:?}");
        assert!(within(failed[11], 3600), "{failed:?}");

        stats.on_worked();
        let worked = delays(&mut stats);
        assert!(within(worked[0], 2), "{worked:?}");
        assert!(within(worked[11], 300), "{worked:?}");
    }
}
