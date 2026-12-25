//! Why a job makes no progress, as a code for programs and in words for the user.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::queue::PauseReason;

/// A download that got no byte for this long is stalled.
pub const LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, Default)]
pub struct Peers {
    pub seen: u32,
    /// Connected now.
    pub live: u32,
    /// Connected and with a complete copy.
    pub seeders: u32,
}

/// What a transfer is doing.
#[derive(Debug, Clone, Copy)]
pub enum Activity {
    FetchingFileList,
    CheckingFiles,
    Online {
        peers: Peers,
        /// How many the torrent names, whatever their state.
        web_seeds: usize,
        /// Since the last received byte.
        silent: Duration,
    },
    /// Getting a file from a web server.
    Web {
        /// Since the last received byte.
        silent: Duration,
    },
}

/// The short form of the sentence that [`reason`] gives with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cause {
    Paused,
    DiskFull,
    NetworkHeld,
    NoSlot,
    FileList,
    DiskCheck,
    NoPeers,
    NoAnswer,
    NoCompleteCopy,
    PeersSilent,
}

/// What can keep one job from moving.
#[derive(Debug, Default)]
pub struct Conditions<'a> {
    pub paused: Option<PauseReason>,
    /// Why this job may not use the network.
    pub held: Option<&'a str>,
    /// `max_active`, if the job waits because that many others run.
    pub no_slot: Option<usize>,
    pub activity: Option<Activity>,
}

/// The first of the conditions that holds. `None` for a job that moves.
pub fn reason(conditions: &Conditions<'_>, limit: Duration) -> Option<(Cause, String)> {
    if let Some(paused) = conditions.paused {
        let cause = match paused {
            PauseReason::User => Cause::Paused,
            PauseReason::DiskFull => Cause::DiskFull,
        };
        return Some((cause, paused.to_string()));
    }
    if let Some(held) = conditions.held {
        return Some((Cause::NetworkHeld, held.to_owned()));
    }
    if let Some(max_active) = conditions.no_slot {
        let told = format!("waits until another download ends (max_active is {max_active})");
        return Some((Cause::NoSlot, told));
    }
    let (cause, told) = match conditions.activity? {
        Activity::FetchingFileList => {
            (Cause::FileList, "asking peers for the file list".to_owned())
        }
        Activity::CheckingFiles => (Cause::DiskCheck, "checking the data on disk".to_owned()),
        Activity::Online {
            peers,
            web_seeds,
            silent,
        } => {
            if silent < limit {
                return None;
            }
            let (cause, told) = stalled(peers);
            (cause, told + silent_web_seeds(web_seeds))
        }
        Activity::Web { silent } => {
            if silent < limit {
                return None;
            }
            (Cause::NoAnswer, "the server sends nothing".to_owned())
        }
    };
    Some((cause, told))
}

fn stalled(
    Peers {
        seen,
        live,
        seeders,
    }: Peers,
) -> (Cause, String) {
    let counted = |count| {
        let noun = if count == 1 { "peer" } else { "peers" };
        format!("{count} {noun}")
    };
    if seen == 0 {
        (Cause::NoPeers, "no peers found yet".to_owned())
    } else if live == 0 {
        let told = format!("found {}, but none answers", counted(seen));
        (Cause::NoAnswer, told)
    } else if seeders == 0 {
        let told = format!(
            "connected to {}, but none has a complete copy",
            counted(live)
        );
        (Cause::NoCompleteCopy, told)
    } else {
        let send = if live == 1 { "it sends" } else { "they send" };
        let told = format!("connected to {}, but {send} nothing", counted(live));
        (Cause::PeersSilent, told)
    }
}

/// Goes on after what is said about the peers.
fn silent_web_seeds(count: usize) -> &'static str {
    match count {
        0 => "",
        1 => ", and its web seed sends nothing",
        _ => ", and none of its web seeds sends anything",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(seen: u32, live: u32, seeders: u32, silent: Duration) -> Conditions<'static> {
        let peers = Peers {
            seen,
            live,
            seeders,
        };
        Conditions {
            activity: Some(Activity::Online {
                peers,
                web_seeds: 0,
                silent,
            }),
            ..Default::default()
        }
    }

    fn told(conditions: &Conditions<'_>) -> Option<String> {
        reason(conditions, LIMIT).map(|(_, told)| told)
    }

    #[test]
    fn each_cause_goes_with_its_sentence() {
        let doing = |activity| Conditions {
            activity: Some(activity),
            ..Default::default()
        };
        let paused = |paused| Conditions {
            paused: Some(paused),
            ..Default::default()
        };
        let held = Conditions {
            held: Some("the VPN is off"),
            ..Default::default()
        };
        let no_slot = Conditions {
            no_slot: Some(2),
            ..Default::default()
        };
        for (conditions, cause, start) in [
            (paused(PauseReason::User), Cause::Paused, "paused until"),
            (
                paused(PauseReason::DiskFull),
                Cause::DiskFull,
                "paused because the disk is full",
            ),
            (held, Cause::NetworkHeld, "the VPN is off"),
            (no_slot, Cause::NoSlot, "waits until another download ends"),
            (
                doing(Activity::FetchingFileList),
                Cause::FileList,
                "asking peers for the file list",
            ),
            (
                doing(Activity::CheckingFiles),
                Cause::DiskCheck,
                "checking the data on disk",
            ),
            (
                doing(Activity::Web { silent: LIMIT }),
                Cause::NoAnswer,
                "the server sends nothing",
            ),
            (online(0, 0, 0, LIMIT), Cause::NoPeers, "no peers found yet"),
            (online(7, 0, 0, LIMIT), Cause::NoAnswer, "found 7 peers"),
            (
                online(7, 2, 0, LIMIT),
                Cause::NoCompleteCopy,
                "connected to 2 peers, but none has",
            ),
            (
                online(7, 2, 1, LIMIT),
                Cause::PeersSilent,
                "connected to 2 peers, but they send",
            ),
        ] {
            let (given, told) = reason(&conditions, LIMIT).expect("waits");
            assert_eq!(given, cause, "{told}");
            assert!(told.starts_with(start), "{cause:?}: {told}");
        }
    }

    #[test]
    fn a_silent_download_says_what_it_knows_about_peers() {
        for (seen, live, seeders, text) in [
            (0, 0, 0, "no peers found yet"),
            (1, 0, 0, "found 1 peer, but none answers"),
            (7, 0, 0, "found 7 peers, but none answers"),
            (
                7,
                2,
                0,
                "connected to 2 peers, but none has a complete copy",
            ),
            (7, 2, 1, "connected to 2 peers, but they send nothing"),
            (1, 1, 1, "connected to 1 peer, but it sends nothing"),
        ] {
            let conditions = online(seen, live, seeders, LIMIT);
            assert_eq!(told(&conditions).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_silent_download_with_web_seeds_says_that_none_delivers() {
        for (seen, web_seeds, text) in [
            (0, 1, "no peers found yet, and its web seed sends nothing"),
            (
                1,
                2,
                "found 1 peer, but none answers, and none of its web seeds sends anything",
            ),
        ] {
            let peers = Peers {
                seen,
                ..Default::default()
            };
            let told_after = |silent| {
                let activity = Activity::Online {
                    peers,
                    web_seeds,
                    silent,
                };
                told(&Conditions {
                    activity: Some(activity),
                    ..Default::default()
                })
            };
            assert_eq!(told_after(LIMIT).as_deref(), Some(text));
            assert_eq!(told_after(Duration::ZERO), None);
        }
    }

    #[test]
    fn a_download_is_stalled_after_30_seconds_without_a_byte() {
        let just_under = Duration::from_millis(29_999);
        assert_eq!(told(&online(0, 0, 0, Duration::ZERO)), None);
        assert_eq!(told(&online(0, 0, 0, just_under)), None);
        assert!(told(&online(0, 0, 0, Duration::from_secs(30))).is_some());
    }

    #[test]
    fn the_work_before_the_download_is_named_at_once() {
        for (activity, text) in [
            (Activity::FetchingFileList, "asking peers for the file list"),
            (Activity::CheckingFiles, "checking the data on disk"),
        ] {
            let conditions = Conditions {
                activity: Some(activity),
                ..Default::default()
            };
            assert_eq!(told(&conditions).as_deref(), Some(text));
        }
        assert_eq!(told(&Conditions::default()), None);
    }

    #[test]
    fn the_first_unmet_condition_wins() {
        let mut conditions = Conditions {
            paused: Some(PauseReason::DiskFull),
            held: Some("the VPN is off"),
            no_slot: Some(2),
            ..online(0, 0, 0, LIMIT)
        };
        assert_eq!(told(&conditions), Some(PauseReason::DiskFull.to_string()));
        conditions.paused = Some(PauseReason::User);
        assert_eq!(told(&conditions), Some(PauseReason::User.to_string()));
        conditions.paused = None;
        assert_eq!(told(&conditions).as_deref(), Some("the VPN is off"));
        conditions.held = None;
        let slot = "waits until another download ends (max_active is 2)";
        assert_eq!(told(&conditions).as_deref(), Some(slot));
        conditions.no_slot = None;
        assert_eq!(told(&conditions).as_deref(), Some("no peers found yet"));
    }
}
