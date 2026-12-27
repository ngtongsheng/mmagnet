use mmagnet::adapter_kind::AdapterKind;
use mmagnet::worker::ipc::NetworkStatus;

use super::*;

fn choice(name: &str, connected: bool) -> AdapterChoice {
    AdapterChoice {
        name: name.to_owned(),
        kind: AdapterKind::Other,
        connected,
        problem: (!connected).then(|| "not connected".to_owned()),
    }
}

#[test]
fn an_unknown_adapter_is_refused() {
    let listed = || vec![choice("Ethernet", true)];
    let current = || Some("Old VPN".to_owned());

    assert_eq!(
        named("Ethernet", listed(), current()),
        Ok("Ethernet".to_owned())
    );
    assert_eq!(
        named("Old VPN", listed(), current()),
        Ok("Old VPN".to_owned())
    );
    assert!(named("WireGuard", listed(), current()).is_err());
    assert!(named("", listed(), None).is_err());
}

#[test]
fn a_locked_adapter_that_is_not_listed_is_shown_as_not_connected() {
    let shown = adapters(vec![choice("Ethernet", true)], Some("Old VPN"));
    let named: Vec<_> = shown
        .iter()
        .map(|a| (a.name.as_str(), a.connected))
        .collect();

    assert_eq!(named, [("Ethernet", true), ("Old VPN", false)]);
    assert_eq!(adapters(vec![choice("a", true)], Some("a")).len(), 1);
    let kinds: Vec<_> = shown.iter().map(|a| a.kind).collect();
    assert_eq!(kinds, [Some(AdapterKind::Other), None]);
}

#[test]
fn every_update_of_a_lock_has_a_sentence() {
    let active = |state| {
        LockUpdate::Active(NetworkStatus {
            vpn_adapter: None,
            state,
        })
    };
    let held = NetworkState::Held {
        reason: "gone".to_owned(),
    };
    let cases = [
        (false, active(NetworkState::Open), false, "lock is off"),
        (
            true,
            active(NetworkState::Locked { dns: true }),
            false,
            "chosen adapter",
        ),
        (
            true,
            active(NetworkState::Locked { dns: false }),
            true,
            "names no DNS server. Magnet cannot look up trackers or websites through it",
        ),
        (true, active(held), false, "downloads wait: gone."),
        (true, LockUpdate::NoWorker, false, "next background worker"),
        (false, LockUpdate::OlderWorker, false, "lock is off"),
        (
            true,
            LockUpdate::OlderWorker,
            true,
            "still use the normal connection",
        ),
        (
            true,
            LockUpdate::NotTaken("busy".to_owned()),
            true,
            "did not take the lock",
        ),
        (
            false,
            LockUpdate::NotTaken("busy".to_owned()),
            true,
            "keep the old lock: busy.",
        ),
    ];
    for (locking, update, stays, part) in cases {
        let outcome = lock_outcome(locking, &update);
        assert_eq!(outcome.stays, stays, "{update:?}");
        assert!(outcome.sentence.contains(part), "{}", outcome.sentence);
    }
}

#[test]
fn every_verdict_has_a_sentence_and_only_hidden_is_green() {
    let seen = |address: &str| Sighting::Seen(address.parse().expect("address"));
    let report = |verdict| LeakReport {
        service: "check.example".to_owned(),
        vpn_adapter: Some("WireGuard".to_owned()),
        locked: Some(seen("203.0.113.24")),
        normal: seen("198.51.100.7"),
        verdict,
    };
    for verdict in [
        LeakVerdict::Hidden,
        LeakVerdict::Exposed,
        LeakVerdict::Unknown,
        LeakVerdict::NoConnection,
        LeakVerdict::Off,
    ] {
        let answer = leak_answer(&report(verdict));
        assert!(!answer.title.is_empty());
        assert!(answer.text.contains("check.example"), "{}", answer.text);
        assert_eq!(answer.tone == Tone::Done, verdict == LeakVerdict::Hidden);
    }
    assert_eq!(
        leak_answer(&report(LeakVerdict::Hidden)).text,
        "check.example sees 203.0.113.24, not 198.51.100.7."
    );
}
