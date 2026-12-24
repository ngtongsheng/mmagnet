//! The peers of a torrent that are to be connected, while they wait for a free slot.

use std::{collections::VecDeque, net::SocketAddr};

/// What is known of a peer that is to be connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PeerHistory {
    Untried,
    /// It has sent us data before.
    Worked,
    /// We tried, and got nothing.
    Failed,
}

/// Peers that have only failed get a slot after all others: they are retried often, and there can be
/// many of them.
#[derive(Default)]
pub(super) struct WaitingPeers {
    first: VecDeque<(SocketAddr, PeerHistory)>,
    failed: VecDeque<SocketAddr>,
}

impl WaitingPeers {
    pub fn push(&mut self, addr: SocketAddr, history: PeerHistory) {
        match history {
            PeerHistory::Failed => self.failed.push_back(addr),
            PeerHistory::Untried | PeerHistory::Worked => self.first.push_back((addr, history)),
        }
    }

    pub fn pop(&mut self) -> Option<SocketAddr> {
        let first = self.first.pop_front().map(|(addr, _)| addr);
        first.or_else(|| self.failed.pop_front())
    }

    pub fn is_empty(&self) -> bool {
        self.first.is_empty() && self.failed.is_empty()
    }

    pub fn has_untried(&self) -> bool {
        self.first
            .iter()
            .any(|(_, history)| *history == PeerHistory::Untried)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_peers_come_after_all_others() {
        let peer = |port| SocketAddr::from(([127, 0, 0, 1], port));
        let mut waiting = WaitingPeers::default();
        waiting.push(peer(1), PeerHistory::Failed);
        waiting.push(peer(2), PeerHistory::Worked);
        assert!(!waiting.has_untried());
        waiting.push(peer(3), PeerHistory::Untried);
        assert!(waiting.has_untried());

        let order: Vec<_> = std::iter::from_fn(|| waiting.pop()).collect();
        assert_eq!(order, [peer(2), peer(3), peer(1)]);
        assert!(waiting.is_empty());
    }
}
