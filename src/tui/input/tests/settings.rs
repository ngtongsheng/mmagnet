use std::num::{NonZeroU32, NonZeroUsize};
use std::time::Instant;

use mmagnet::config::ConfigError;
use mmagnet::settings::{Saved, WorkerUpdate};

use super::super::super::fixtures::config;
use super::*;

/// The queue with the Settings modal open over 100 KiB/s and 2 downloads.
fn open() -> App {
    let mut app = delivered();
    press(&mut app, KeyCode::Char('s'));
    assert!(app.settings_wanted);
    app.show_settings(Ok(config(100, 2)));
    app
}

fn fields(app: &App) -> [&str; 2] {
    let Screen::Settings(dialog) = &app.screen else {
        panic!("no settings: {:?}", app.screen);
    };
    [0, 1].map(|index| dialog.modal.text(index).expect("field"))
}

fn problem(app: &App) -> &str {
    let Screen::Settings(dialog) = &app.screen else {
        panic!("no settings: {:?}", app.screen);
    };
    dialog.problem.as_deref().expect("problem")
}

fn enter_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

/// Empties the focused field and types into it.
fn replace(app: &mut App, text: &str) {
    press(app, KeyCode::End);
    for _ in 0..20 {
        press(app, KeyCode::Backspace);
    }
    enter_text(app, text);
}

fn limits(upload: u32, active: usize) -> Option<Request> {
    Some(Request::SetLimits {
        upload_limit_kbps: NonZeroU32::new(upload).expect("nonzero"),
        max_active: NonZeroUsize::new(active).expect("nonzero"),
    })
}

fn saved(worker: WorkerUpdate) -> Result<Saved, ConfigError> {
    Ok(Saved {
        config: config(250, 1),
        worker,
    })
}

#[test]
fn s_and_the_button_open_the_modal_with_the_current_values() {
    assert_eq!(fields(&open()), ["100", "2"]);

    for mut app in [App::default(), delivered()] {
        assert_eq!(click(&mut app, "Settings s"), None);
        assert!(app.settings_wanted);
        app.show_settings(Ok(config(64, 7)));
        assert_eq!(fields(&app), ["64", "7"]);
        assert!(!app.settings_wanted);
    }
}

#[test]
fn an_invalid_file_is_reported_and_opens_nothing() {
    let mut app = App::default();
    press(&mut app, KeyCode::Char('s'));
    app.show_settings(Err(ConfigError::BadValue {
        key: "max_active",
        problem: "broken".to_owned(),
    }));
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(
        app.notice.as_deref(),
        Some("config key `max_active`: broken")
    );
}

#[test]
fn input_after_s_waits_for_the_modal() {
    let mut app = App::default();
    let keys = [KeyCode::Char('s'), KeyCode::Char('q')];
    let mut waiting = VecDeque::from(keys.map(|code| Event::Key(KeyEvent::from(code))));
    read(
        &mut app,
        &mut Regions::default(),
        Instant::now(),
        Duration::ZERO,
        |_| Ok(waiting.pop_front()),
        |request| panic!("sent {request:?}"),
    )
    .expect("input");
    assert!(app.settings_wanted && !app.quit);
    assert_eq!(app.typed_ahead.len() + waiting.len(), 1);
}

#[test]
fn edited_values_are_saved_by_enter_and_only_digits_are_typed() {
    let mut app = open();
    replace(&mut app, "2x5 q-0");
    assert_eq!(fields(&app), ["250", "2"]);
    press(&mut app, KeyCode::Tab);
    replace(&mut app, "5");
    assert_eq!(press(&mut app, KeyCode::Enter), limits(250, 5));
    // The modal waits for the answer, and one Save is enough.
    assert_eq!(fields(&app), ["250", "5"]);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
}

#[test]
fn tab_arrows_and_clicks_change_the_field() {
    let mut app = open();
    press(&mut app, KeyCode::Down);
    enter_text(&mut app, "1");
    press(&mut app, KeyCode::Up);
    enter_text(&mut app, "2");
    assert_eq!(fields(&app), ["1002", "21"]);
    press(&mut app, KeyCode::Tab);
    enter_text(&mut app, "3");
    press(&mut app, KeyCode::BackTab);
    enter_text(&mut app, "4");
    assert_eq!(fields(&app), ["10024", "213"]);

    click(&mut app, "Downloads at once");
    enter_text(&mut app, "5");
    click(&mut app, "Upload limit");
    enter_text(&mut app, "6");
    assert_eq!(fields(&app), ["100246", "2135"]);
    // On a button there is no telling which field is meant.
    press(&mut app, KeyCode::BackTab);
    enter_text(&mut app, "7");
    press(&mut app, KeyCode::Backspace);
    assert_eq!(fields(&app), ["100246", "2135"]);
    assert_eq!(click(&mut app, "Save ⏎"), limits(100_246, 2135));
}

#[test]
fn a_value_that_cannot_be_saved_keeps_the_modal_open_with_the_reason() {
    let cases = [
        (0, "", "type the upload limit"),
        (0, "15", "the upload limit must be at least 16"),
        (0, "4294967296", "the upload limit is too large"),
        (1, "", "type the number of downloads"),
        (1, "0", "the number of downloads must be at least 1"),
        (1, "4294967296", "the number of downloads is too large"),
    ];
    for (field, typed, reason) in cases {
        let mut app = open();
        if field == 1 {
            press(&mut app, KeyCode::Down);
        }
        replace(&mut app, typed);
        assert_eq!(press(&mut app, KeyCode::Enter), None, "{typed:?}");
        assert_eq!(problem(&app), reason);
        assert_eq!(fields(&app)[field], typed);
    }
}

#[test]
fn esc_and_cancel_change_nothing() {
    let mut app = open();
    replace(&mut app, "500");
    assert_eq!(press(&mut app, KeyCode::Esc), None);
    assert!(matches!(app.screen, Screen::Queue));

    let mut app = open();
    assert_eq!(click(&mut app, "Cancel Esc"), None);
    assert!(matches!(app.screen, Screen::Queue));

    let mut app = open();
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(press(&mut app, KeyCode::Enter), None);
    assert!(matches!(app.screen, Screen::Queue));
}

#[test]
fn a_saved_change_closes_the_modal_and_names_the_values() {
    let values = "saved: upload limit 250 KiB/s, 1 download at once";
    for worker in [WorkerUpdate::Active, WorkerUpdate::NoWorker] {
        let mut app = open();
        press(&mut app, KeyCode::Enter);
        app.settings_saved(saved(worker));
        assert!(matches!(app.screen, Screen::Queue));
        assert_eq!(app.notice.as_deref(), Some(values));
    }

    let mut app = open();
    press(&mut app, KeyCode::Enter);
    app.settings_saved(saved(WorkerUpdate::NotTaken("it is busy".to_owned())));
    assert!(matches!(app.screen, Screen::Queue));
    let both = format!("{values}; not taken by the worker: it is busy");
    assert_eq!(app.notice, Some(both));
}

#[test]
fn a_failed_save_keeps_what_was_typed() {
    let failed = || {
        Err(ConfigError::BadValue {
            key: "output_dir",
            problem: "broken".to_owned(),
        })
    };
    let mut app = open();
    replace(&mut app, "300");
    press(&mut app, KeyCode::Enter);
    app.settings_saved(failed());
    assert_eq!(problem(&app), "config key `output_dir`: broken");
    assert_eq!(fields(&app), ["300", "2"]);
    assert_eq!(press(&mut app, KeyCode::Enter), limits(300, 2));

    // Closed while the Save ran: the outcome is still told.
    press(&mut app, KeyCode::Esc);
    app.settings_saved(failed());
    assert!(matches!(app.screen, Screen::Queue));
    assert_eq!(
        app.notice.as_deref(),
        Some("config key `output_dir`: broken")
    );
}
