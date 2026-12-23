//! A window that a click opened: what it asks for, and what its picker ignores at first.

use std::fs;
use std::path::PathBuf;

use rsmagnet::worker::ipc::{Preview, PreviewFile, Response};

use super::super::super::fixtures::folder;
use super::*;

const LINK: &str = "magnet:?xt=urn:btih:test";

/// The window of a click on a link, with its request answered by `reply`.
fn clicked(reply: Result<Response, String>) -> App {
    let mut app = App::default();
    let request = app.open(Ok(PathBuf::from(LINK))).expect("request");
    let source = Source::Magnet(LINK.to_owned());
    assert_eq!(request, Request::Preview { source });
    assert!(matches!(app.screen, Screen::Loading { .. }));
    app.receive(&request, reply);
    app
}

fn picker() -> App {
    let file = PreviewFile {
        index: 0,
        path: vec!["a.mkv".to_owned()],
        size: 1,
        allowlisted: true,
    };
    let list = Preview {
        name: "Show".to_owned(),
        info_hash: "1".to_owned(),
        files: vec![file],
    };
    clicked(Ok(Response::Preview(list)))
}

/// One round of the event loop, `at` this time, with these events waiting.
fn round_in(app: &mut App, regions: &mut Regions, at: Instant, events: &[Event]) -> Vec<Request> {
    let mut waiting: VecDeque<Event> = events.iter().cloned().collect();
    let mut sent = Vec::new();
    read(
        app,
        regions,
        at,
        Duration::ZERO,
        |_| Ok(waiting.pop_front()),
        |request| sent.push(request),
    )
    .expect("input");
    assert!(app.quit || waiting.is_empty(), "input was left waiting");
    sent
}

fn round(app: &mut App, at: Instant, events: &[Event]) -> Vec<Request> {
    round_in(app, &mut Regions::default(), at, events)
}

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::from(code))
}

fn after(start: Instant, millis: u64) -> Instant {
    start + Duration::from_millis(millis)
}

fn adds(sent: &[Request]) -> bool {
    matches!(sent, [Request::Add { files, .. }] if *files == Some(vec![0]))
}

#[test]
fn enter_downloads_only_once_the_picker_has_been_on_screen_for_a_second() {
    let mut app = picker();
    let start = Instant::now();
    for millis in [0, 500, 999] {
        let sent = round(&mut app, after(start, millis), &[key(KeyCode::Enter)]);
        assert_eq!(sent, [], "{millis}");
    }
    // Waiting when the second ends, so it arrived before.
    assert_eq!(
        round(&mut app, after(start, 1000), &[key(KeyCode::Enter)]),
        []
    );
    assert!(matches!(app.screen, Screen::Picker(_)));
    let sent = round(&mut app, after(start, 1100), &[key(KeyCode::Enter)]);
    assert!(adds(&sent), "{sent:?}");
}

#[test]
fn a_deaf_picker_takes_no_other_key_and_no_click() {
    let mut app = picker();
    let mut regions = Regions::default();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
    let draw = |frame: &mut ratatui::Frame| view::draw(frame, &app, &mut regions);
    terminal.draw(draw).expect("draw");
    // Every cell, so every button and row of the picker.
    let clicks = (0..24).flat_map(|row| (0..80).map(move |column| (column, row)));
    let mut events: Vec<Event> = clicks
        .map(|(column, row)| {
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })
        })
        .collect();
    events.extend([KeyCode::Esc, KeyCode::Char(' '), KeyCode::Char('n')].map(key));
    let start = Instant::now();
    assert_eq!(round_in(&mut app, &mut regions, start, &events), []);
    let sent = round(&mut app, after(start, 1000), &[]);
    assert_eq!(sent, []);
    let sent = round(&mut app, after(start, 1100), &[key(KeyCode::Enter)]);
    assert!(adds(&sent), "{sent:?}");
}

#[test]
fn ctrl_c_quits_a_deaf_picker() {
    let ctrl_c = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    let start = Instant::now();
    for millis in [0, 1000] {
        let mut app = picker();
        round(&mut app, start, &[]);
        let events = [key(KeyCode::Enter), ctrl_c.clone()];
        assert_eq!(round(&mut app, after(start, millis), &events), []);
        assert!(app.quit, "{millis}");
    }
}

#[test]
fn a_window_too_small_for_the_picker_does_not_count() {
    let mut app = picker();
    let mut regions = Regions::default();
    regions.blind();
    let start = Instant::now();
    for millis in [0, 2000] {
        let events = [key(KeyCode::Esc)];
        let sent = round_in(&mut app, &mut regions, after(start, millis), &events);
        assert_eq!(sent, []);
    }
    // Now large enough: the second starts here.
    for millis in [3000, 3900] {
        let sent = round(&mut app, after(start, millis), &[key(KeyCode::Enter)]);
        assert_eq!(sent, [], "{millis}");
    }
    round(&mut app, after(start, 4000), &[]);
    let sent = round(&mut app, after(start, 4100), &[key(KeyCode::Enter)]);
    assert!(adds(&sent), "{sent:?}");
}

#[test]
fn leaving_the_picker_or_the_loading_screen_sends_nothing() {
    let mut app = picker();
    let start = Instant::now();
    round(&mut app, start, &[]);
    round(&mut app, after(start, 1000), &[]);
    let sent = round(&mut app, after(start, 1100), &[key(KeyCode::Esc)]);
    assert_eq!(sent, []);
    assert!(matches!(app.screen, Screen::Queue));

    let mut app = App::default();
    app.open(Ok(PathBuf::from(LINK)));
    assert_eq!(press(&mut app, KeyCode::Esc), None);
    assert_eq!(typed(&app), LINK);
}

#[test]
fn a_failed_preview_shows_the_reason_and_keeps_the_link() {
    for reason in ["no file list", "held by the VPN lock"] {
        let app = clicked(Err(reason.to_owned()));
        assert_eq!(typed(&app), LINK);
        assert_eq!(app.notice.as_deref(), Some(reason));
    }
}

#[test]
fn a_torrent_file_is_listed_and_recorded_as_the_origin() {
    let downloads = folder(&["a.torrent"]);
    let path = downloads.path().join("a.torrent");
    let mut app = App::default();
    let request = app.open(Ok(path.clone())).expect("request");
    let source = Source::Torrent(b"a.torrent".to_vec());
    assert_eq!(request, Request::Preview { source });
    assert!(matches!(&app.screen, Screen::Loading { origin, .. } if *origin == Some(path.clone())));

    fs::remove_file(&path).expect("remove");
    let mut app = App::default();
    assert_eq!(app.open(Ok(path)), None);
    assert!(
        app.notice
            .is_some_and(|notice| notice.contains("a.torrent"))
    );
}

#[test]
fn refused_input_sends_nothing_and_leaves_the_field_empty() {
    let mut app = App::default();
    assert_eq!(app.open(Err("refused: why")), None);
    assert_eq!(typed(&app), "");
    assert_eq!(app.notice.as_deref(), Some("refused: why"));
}
