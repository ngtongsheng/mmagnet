use ratatui::Terminal;
use ratatui::backend::TestBackend;
use rsmagnet::gate::HeldReason;
use rsmagnet::worker::ipc::{Request, Response};

use super::super::fixtures::{held, job, listing, picking};
use super::*;

const HOSTILE: &str = "Sh\u{1b}[31mow\r\n\u{202E}\u{200B}";

/// The rows of an 80x24 terminal.
fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("terminal");
    terminal.draw(|frame| draw(frame, app)).expect("draw");
    let buffer = terminal.backend().buffer();
    let rows: Vec<String> = buffer
        .content
        .chunks(usize::from(buffer.area.width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect();
    let screen = rows.join("\n");
    assert!(screen.contains(VPN_WARNING), "{screen}");
    assert!(
        !screen.contains(['\u{1b}', '\u{202E}', '\u{200B}']),
        "{screen:?}"
    );
    screen
}

#[track_caller]
fn shows(screen: &str, expected: &[&str]) {
    for text in expected {
        assert!(screen.contains(text), "no {text:?} in\n{screen}");
    }
}

#[test]
fn queue_shows_name_state_progress_and_speed() {
    shows(&screen(&App::default()), &["No jobs. Press a to add one."]);
    let app = listing(vec![
        job("1", HOSTILE, JobState::Downloading, Vec::new()),
        job("2", &"long ".repeat(40), JobState::Done, Vec::new()),
    ]);
    let screen = screen(&app);
    shows(
        &screen,
        &[
            "> Sh[31mow",
            "downloading 45%",
            "1.2 MiB/s",
            "50.0 KiB/s",
            "done        100%",
            "…",
            "a add  c cancel  q quit",
        ],
    );
}

#[test]
fn picker_marks_what_is_picked_and_keeps_the_end_of_long_names() {
    let disguised = format!("movie.mp4{}.exe", " ".repeat(200));
    let app = picking(&[("Season 1/e1.mkv", true), (&disguised, false)]);
    let screen = screen(&app);
    shows(
        &screen,
        &[
            "Some Show - 1 of 2 picked, 1.0 MiB",
            "> [x] 1.0 MiB    Season 1/e1.mkv",
            "[ ] 1.0 MiB    movie.mp4 .exe",
            "will be held",
            "Space toggle  Enter download  Esc back",
        ],
    );
}

#[test]
fn job_view_gives_each_file_its_verdict_and_reason() {
    let files = vec![
        held(0, "virus.mkv", HeldReason::Threat, "Trojan:Test"),
        held(1, HOSTILE, HeldReason::TypeMismatch, "looks like\npebin"),
    ];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    app.open_job();
    let threat = screen(&app);
    shows(
        &threat,
        &[
            "Show  held",
            "> held: threat",
            "held: type-mismatch",
            "held: threat, can never be released",
            "Why: Trojan:Test",
        ],
    );
    assert!(!threat.contains("r release"), "{threat}");

    app.move_by(1);
    shows(
        &screen(&app),
        &[
            "File: Sh[31mow",
            "Why: looks like pebin",
            "r release  Esc back",
        ],
    );
}

#[test]
fn release_question_names_the_file_and_the_reason() {
    let name = format!(
        "{}movie.mp4{}.exe",
        "very-long-".repeat(60),
        " ".repeat(300)
    );
    let detail = "extension is not on the allowlist; also not scanned: Defender is off";
    let files = vec![held(0, &name, HeldReason::NotAllowlisted, detail)];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    app.open_job();
    app.ask_release();
    shows(
        &screen(&app),
        &[
            "Release this file?",
            "Held as: not-allowlisted",
            "File: very-long-",
            ".exe",
            "Why: extension is not on the allowlist",
            "Defender is off",
            "Press y to release it.",
            "y release  any other key keeps it held",
        ],
    );
}

#[test]
fn adding_loading_and_cancelling_say_what_happens_next() {
    let mut app = App::default();
    app.start_add();
    for c in "magnet:?xt=urn:btih:abc".chars() {
        app.type_char(c);
    }
    shows(
        &screen(&app),
        &["magnet:?xt=urn:btih:abc_", "Enter list files  Esc back"],
    );
    assert!(app.submit().is_some());
    shows(&screen(&app), &["up to 60 s", "Esc back"]);

    let mut running = job("7", "Show", JobState::Downloading, Vec::new());
    running.job.detail = Some("tracker unreachable".to_owned());
    let mut app = listing(vec![running]);
    app.open_job();
    shows(
        &screen(&app),
        &[
            "Show  downloading  45%",
            "tracker unreachable",
            "No file list yet.",
            "c cancel  Esc back",
        ],
    );
    app.ask_cancel();
    shows(
        &screen(&app),
        &["Job 7: Show", "stays in quarantine", "y cancel the job"],
    );
}

#[test]
fn errors_show_above_the_warning() {
    let mut app = App::default();
    let problem = format!("no background worker: {}\nsee worker.log", "x".repeat(300));
    app.receive(&Request::List, Err(problem));
    shows(
        &screen(&app),
        &["no background worker: xxx", "see worker.log"],
    );
    app.receive(&Request::List, Ok(Response::Jobs(Vec::new())));
    assert!(!screen(&app).contains("no background worker"));
}

#[test]
fn text_is_cut_in_the_middle() {
    assert_eq!(fit("short", 5), "short");
    assert_eq!(fit("abcdefgh.exe", 8), "abc….exe");
    // Wide characters take two columns each.
    assert_eq!(fit("映画映画映画.mkv", 9), "映画….mkv");
    assert_eq!(fit("abc", 0), "…");
}
