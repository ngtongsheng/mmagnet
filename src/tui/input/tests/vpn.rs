use rsmagnet::config::ConfigError;
use rsmagnet::settings::{LockUpdate, SavedLock};
use rsmagnet::worker::ipc::{
    LeakReport, LeakVerdict, NetworkState, NetworkStatus, Response, Sighting,
};

use super::super::super::app::Network;
use super::super::super::fixtures::{adapter, config, network};
use super::*;

const LOCKED: NetworkState = NetworkState::Locked { dns: true };

/// The queue with the VPN modal open, the worker locked to `current` and two adapters listed.
fn open(current: Option<&str>) -> App {
    let mut app = delivered();
    let state = if current.is_some() {
        LOCKED
    } else {
        NetworkState::Open
    };
    network(&mut app, current, state);
    press(&mut app, KeyCode::Char('v'));
    assert!(app.vpn_wanted);
    app.vpn_wanted = false;
    let adapters = vec![adapter("Wi-Fi", true), adapter("Tunnel", true)];
    app.show_adapters(Ok(adapters), None);
    app
}

fn dialog(app: &App) -> &super::super::super::app::VpnDialog {
    let Screen::Vpn(dialog) = &app.screen else {
        panic!("no VPN modal: {:?}", app.screen);
    };
    dialog
}

fn names(app: &App) -> Vec<&str> {
    let choices = dialog(app).choices.iter().flatten();
    choices.map(|choice| choice.name.as_str()).collect()
}

fn lock(adapter: Option<&str>) -> Option<Request> {
    Some(Request::SetVpnLock {
        adapter: adapter.map(str::to_owned),
    })
}

fn saved(adapter: Option<&str>, worker: LockUpdate) -> Result<SavedLock, ConfigError> {
    let mut config = config(100, 2);
    config.vpn_adapter = adapter.map(str::to_owned);
    Ok(SavedLock { config, worker })
}

fn active(adapter: Option<&str>, state: NetworkState) -> LockUpdate {
    LockUpdate::Active(NetworkStatus {
        vpn_adapter: adapter.map(str::to_owned),
        state,
    })
}

#[test]
fn v_and_the_button_in_settings_open_the_modal() {
    let mut app = App::default();
    assert_eq!(press(&mut app, KeyCode::Char('v')), None);
    assert!(app.vpn_wanted);
    assert!(dialog(&app).choices.is_none());

    for by_key in [true, false] {
        let mut app = App::default();
        app.show_settings(Ok(config(100, 2)));
        if by_key {
            press(&mut app, KeyCode::Char('v'));
        } else {
            click(&mut app, "VPN lock v");
        }
        assert!(app.vpn_wanted);
        dialog(&app);
    }
}

#[test]
fn the_current_adapter_is_selected_and_a_missing_one_is_listed() {
    assert_eq!(dialog(&open(None)).row, 0);
    assert_eq!(dialog(&open(Some("Tunnel"))).row, 2);

    let app = open(Some("Gone"));
    assert_eq!(names(&app), ["Wi-Fi", "Tunnel", "Gone"]);
    assert_eq!(dialog(&app).row, 3);
    let missing = dialog(&app).choices.iter().flatten().next_back();
    assert!(missing.is_some_and(|choice| !choice.connected));
}

#[test]
fn a_worker_that_cannot_say_leaves_the_current_one_to_the_file() {
    let mut app = App::default();
    app.receive(&Request::Network, Err("unknown request".to_owned()));
    assert!(matches!(app.network, Some(Network::Unknown)));
    assert_eq!(app.notice, None);
    app.open_vpn();
    app.show_adapters(Ok(vec![adapter("Wi-Fi", true)]), Some("Wi-Fi".to_owned()));
    assert_eq!(dialog(&app).row, 1);
}

#[test]
fn arrows_and_clicks_choose_and_enter_saves_once() {
    let mut app = open(None);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Up);
    assert_eq!(dialog(&app).row, 1);
    click(&mut app, "Tunnel");
    assert_eq!(dialog(&app).row, 2);
    assert_eq!(press(&mut app, KeyCode::Enter), lock(Some("Tunnel")));
    assert_eq!(press(&mut app, KeyCode::Enter), None);

    app.lock_saved(saved(Some("Tunnel"), active(Some("Tunnel"), LOCKED)));
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(
        app.notice.as_deref(),
        Some("VPN lock saved: all traffic uses the chosen adapter")
    );
    assert!(matches!(&app.network, Some(Network::Known(status)) if status.state == LOCKED));
}

#[test]
fn nothing_is_saved_while_the_adapters_are_read_or_on_esc() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(press(&mut app, KeyCode::Enter), None);

    let mut app = open(None);
    press(&mut app, KeyCode::Down);
    assert_eq!(press(&mut app, KeyCode::Esc), None);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn turning_the_lock_off_asks_first_with_the_safe_button_focused() {
    let mut app = open(Some("Wi-Fi"));
    press(&mut app, KeyCode::Up);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(app.asking());
    // Enter keeps the lock.
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(!app.asking());
    assert_eq!(dialog(&app).row, 0);

    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert_eq!(press(&mut app, KeyCode::Char('y')), lock(None));
    app.lock_saved(saved(None, active(None, NetworkState::Open)));
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(
        app.notice.as_deref(),
        Some("VPN lock is off: downloads use the normal connection")
    );
}

#[test]
fn off_over_no_lock_asks_nothing_but_over_a_held_one_it_asks() {
    let mut app = open(None);
    assert_eq!(press(&mut app, KeyCode::Enter), lock(None));

    let mut app = App::default();
    let reason = "the setting cannot be read".to_owned();
    network(&mut app, None, NetworkState::Held { reason });
    app.open_vpn();
    app.show_adapters(Ok(Vec::new()), None);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(app.asking());
}

#[test]
fn a_lock_the_worker_does_not_keep_to_stays_on_screen() {
    for worker in [
        LockUpdate::OlderWorker,
        LockUpdate::NotTaken("it is busy".to_owned()),
    ] {
        let mut app = open(None);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        app.lock_saved(saved(Some("Wi-Fi"), worker));
        let problem = dialog(&app).problem.clone().expect("problem");
        assert!(problem.starts_with("saved, but"), "{problem}");
        assert!(problem.contains("normal connection"), "{problem}");
        assert_eq!(press(&mut app, KeyCode::Enter), lock(Some("Wi-Fi")));

        // Closed while the Save ran: the outcome is still told.
        press(&mut app, KeyCode::Esc);
        app.lock_saved(saved(Some("Wi-Fi"), LockUpdate::NoWorker));
        assert_eq!(
            app.notice.as_deref(),
            Some("saved: the next background worker uses it")
        );
    }
}

#[test]
fn a_check_shows_that_it_works_then_the_addresses_and_the_verdict() {
    let said = |app: &App| {
        let passages = dialog(app).modal.passages.iter();
        passages
            .map(|passage| passage.text.clone())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut app = open(Some("Tunnel"));
    assert!(said(&app).contains("ipify.org"));
    assert_eq!(
        press(&mut app, KeyCode::Char('c')),
        Some(Request::LeakCheck)
    );
    assert!(said(&app).contains("Asking ipify.org"));
    assert_eq!(press(&mut app, KeyCode::Char('c')), None);

    let report = LeakReport {
        service: "api.ipify.org".to_owned(),
        vpn_adapter: Some("Tunnel".to_owned()),
        locked: Some(Sighting::Seen("203.0.113.7".parse().expect("address"))),
        normal: Sighting::Unknown("no reply within 10 s".to_owned()),
        verdict: LeakVerdict::Unknown,
    };
    app.receive(&Request::LeakCheck, Ok(Response::LeakCheck(report.clone())));
    let said_now = said(&app);
    for expected in [
        "Asked: api.ipify.org",
        "Through Tunnel: 203.0.113.7",
        "Normal connection: unknown (no reply within 10 s)",
        "Unknown: lock works",
    ] {
        assert!(said_now.contains(expected), "{said_now}");
    }

    press(&mut app, KeyCode::Char('c'));
    app.receive(&Request::LeakCheck, Err("no worker".to_owned()));
    assert_eq!(
        dialog(&app).problem.as_deref(),
        Some("check failed: no worker")
    );

    // An answer that comes after the modal is closed is dropped.
    press(&mut app, KeyCode::Char('c'));
    press(&mut app, KeyCode::Esc);
    app.receive(&Request::LeakCheck, Ok(Response::LeakCheck(report)));
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(app.notice, None);
}
