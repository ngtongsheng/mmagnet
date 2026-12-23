use rsmagnet::worker::ipc::{LeakReport, LeakVerdict, NetworkState, Response, Sighting};

use super::super::super::fixtures::{adapter, network};
use super::*;

const LONG: &str = "A tunnel adapter with a name far too long for one line of any window";

fn queued() -> App {
    listing(vec![job("1", "Show", JobState::Queued, files(1))])
}

fn held_by(app: &mut App, name: &str) {
    let reason = format!("the VPN adapter {name:?} is not connected");
    network(app, Some(name), NetworkState::Held { reason });
}

/// The colour of the first cell of this text in the top border.
fn title_colour(app: &App, text: &str) -> ratatui::style::Color {
    let buffer = drawn(app, &mut Regions::default(), 80, 24);
    let top: String = buffer.content[..80].iter().map(|c| c.symbol()).collect();
    let at = top.find(text).expect(text);
    buffer.content[top[..at].chars().count()].fg
}

fn top(app: &App, width: u16) -> String {
    let screen = sized(app, width, 24);
    screen.lines().next().unwrap_or_default().to_owned()
}

#[test]
fn the_title_says_nothing_without_a_lock_or_an_answer() {
    let mut app = queued();
    hides(&top(&app, 80), &["VPN"]);
    network(&mut app, None, NetworkState::Open);
    hides(&top(&app, 80), &["VPN"]);
}

#[test]
fn the_title_names_the_adapter_that_is_locked_or_waited_for() {
    let mut app = queued();
    network(&mut app, Some("Tunnel"), NetworkState::Locked { dns: true });
    for width in [60, 100] {
        shows(
            &top(&app, width),
            &[" rsmagnet ", " VPN: Tunnel ", "↓ 0 B/s"],
        );
    }
    assert_eq!(title_colour(&app, "VPN:"), theme::ACCENT);

    held_by(&mut app, "Tunnel");
    for width in [60, 100] {
        shows(&top(&app, width), &[" VPN lock: waiting for Tunnel "]);
    }
    assert_eq!(title_colour(&app, "VPN lock"), theme::HELD);

    app.receive(&Request::Network, Err("unknown request".to_owned()));
    for width in [60, 100] {
        shows(&top(&app, width), &[" VPN lock: state unknown "]);
    }
}

#[test]
fn a_long_adapter_name_is_cut_in_the_title_and_the_totals_give_way() {
    let running = job("1", "Show", JobState::Downloading, files(2));
    let mut app = listing(vec![running]);
    network(&mut app, Some(LONG), NetworkState::Locked { dns: true });
    let narrow = top(&app, 60);
    shows(&narrow, &[" rsmagnet ", " VPN: A tunnel", "…", "window "]);
    shows(&narrow, &["↓ 1.2 MiB/s"]);
    hides(&narrow, &["↑"]);
    shows(&top(&app, 100), &["↑ 50.0 KiB/s", " VPN: A tunnel", "…"]);

    // The longer words leave no room for a total beside a long name.
    held_by(&mut app, LONG);
    let narrow = top(&app, 60);
    shows(&narrow, &["waiting for A tunnel", "…", "window "]);
    hides(&narrow, &["↓"]);
    shows(
        &top(&app, 100),
        &["↑ 50.0 KiB/s", "waiting for A tunnel", "…"],
    );

    held_by(&mut app, HOSTILE);
    sized(&app, 60, 20);
}

#[test]
fn a_lock_keeps_a_warning_that_does_not_claim_there_is_no_vpn() {
    let locked = "! peers see your IP if the adapter is no VPN";
    let unlocked = "! no VPN: your IP is visible to peers";
    let mut app = queued();
    shows(&screen(&app), &[unlocked]);

    network(&mut app, Some("Tunnel"), NetworkState::Locked { dns: true });
    for width in [60, 100] {
        let screen = sized(&app, width, 20);
        shows(&screen, &[locked]);
        hides(&screen, &["no VPN:"]);
    }
    shows(
        &sized(&app, 59, 20),
        &["peers see your IP if the adapter is no VPN"],
    );
    held_by(&mut app, "Tunnel");
    shows(&screen(&app), &[locked]);

    // A worker that cannot be asked may not keep to a lock.
    app.receive(&Request::Network, Err("unknown request".to_owned()));
    shows(&screen(&app), &[unlocked]);
    network(&mut app, None, NetworkState::Open);
    shows(&screen(&app), &[unlocked]);
}

#[test]
fn a_held_job_says_why_it_waits() {
    let mut waiting = job("1", "Show", JobState::Queued, files(1));
    waiting.waiting = Some("the VPN adapter \"Tunnel\" is not connected".to_owned());
    waiting.job.detail = Some("an older problem".to_owned());
    let mut app = listing(vec![waiting]);
    shows(&screen(&app), &["is not connected"]);
    hides(&screen(&app), &["an older problem"]);
    app.open_job();
    shows(&screen(&app), &["is not connected"]);
}

#[test]
fn the_modal_lists_off_and_the_adapters_and_marks_the_current_one() {
    let mut app = queued();
    network(&mut app, Some(LONG), NetworkState::Locked { dns: true });
    app.open_vpn();
    shows(&screen(&app), &["Reading the network adapters"]);
    let adapters = vec![adapter("Wi-Fi", true), adapter(HOSTILE, true)];
    app.show_adapters(Ok(adapters), None);
    for (width, height) in [(60, 20), (100, 30)] {
        shows(
            &sized(&app, width, height),
            &[
                " VPN lock ",
                "ipify.org",
                "Off",
                "Wi-Fi",
                "…",
                "current, not connected",
                "Cancel Esc",
                "Check c",
                "Save ⏎",
            ],
        );
    }
}

#[test]
fn the_result_of_a_check_fits_the_smallest_window() {
    let mut app = queued();
    app.open_vpn();
    app.show_adapters(Ok(vec![adapter("Wi-Fi", true)]), None);
    assert_eq!(app.check_vpn(), Some(Request::LeakCheck));
    shows(&sized(&app, 60, 20), &["Asking ipify.org"]);
    let seen = |text: &str| Sighting::Seen(text.parse().expect("address"));
    let report = LeakReport {
        service: "api.ipify.org".to_owned(),
        vpn_adapter: Some(LONG.to_owned()),
        locked: Some(seen("203.0.113.7")),
        normal: seen("198.51.100.20"),
        verdict: LeakVerdict::Hidden,
    };
    app.receive(&Request::LeakCheck, Ok(Response::LeakCheck(report)));
    let screen = sized(&app, 60, 20);
    shows(
        &screen,
        &[
            "Asked: api.ipify.org",
            "203.0.113.7",
            "Normal connection: 198.51.100.20",
            "Hidden: outsiders see another address.",
            "Wi-Fi",
            "Save ⏎",
        ],
    );
}

#[test]
fn the_question_before_off_fits_the_smallest_window() {
    let mut app = queued();
    network(&mut app, Some("Wi-Fi"), NetworkState::Locked { dns: true });
    app.open_vpn();
    app.show_adapters(Ok(vec![adapter("Wi-Fi", true)]), None);
    app.move_by(-1);
    assert_eq!(app.save_vpn(), None);
    shows(
        &sized(&app, 60, 20),
        &[
            "Turn the VPN lock off?",
            "normal connection",
            "your address",
            "Keep lock Esc",
            "Turn off y",
        ],
    );
}
