use std::time::{Duration, Instant};

use mmagnet::gate::HeldReason;
use mmagnet::worker::ipc::{JobStatus, Request, Response};
use mmagnet::worker::queue::{FileState, JobFile};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

use super::super::field::Caret;
use super::super::fixtures::{folder, held, job, listing, picking};
use super::super::input::handle;
use super::*;

mod add;
mod pause;
mod settings;
mod vpn;

const HOSTILE: &str = "Sh\u{1b}[31mow\r\n\u{202E}\u{200B}";

fn drawn(app: &App, regions: &mut Regions, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
    terminal
        .draw(|frame| draw(frame, app, regions))
        .expect("draw");
    terminal.backend().buffer().clone()
}

/// The rows of a terminal of this size. The warning is on every one.
fn sized(app: &App, width: u16, height: u16) -> String {
    let buffer = drawn(app, &mut Regions::default(), width, height);
    let rows: Vec<String> = buffer
        .content
        .chunks(usize::from(width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect();
    let screen = rows.join("\n");
    let warning = warning_text(app.network.as_ref());
    assert!(screen.contains(warning), "{screen}");
    assert!(
        !screen.contains(['\u{1b}', '\u{202E}', '\u{200B}']),
        "{screen:?}"
    );
    screen
}

fn screen(app: &App) -> String {
    sized(app, 80, 24)
}

#[track_caller]
fn shows(screen: &str, expected: &[&str]) {
    for text in expected {
        assert!(screen.contains(text), "no {text:?} in\n{screen}");
    }
}

#[track_caller]
fn hides(screen: &str, unexpected: &[&str]) {
    for text in unexpected {
        assert!(!screen.contains(text), "{text:?} in\n{screen}");
    }
}

fn files(count: usize) -> Vec<JobFile> {
    let file = |index| JobFile {
        index,
        path: vec![format!("episode-{index:02}.mkv")],
        size: 3 << 20,
        state: FileState::Pending,
    };
    (0..count).map(file).collect()
}

fn jobs(count: usize) -> Vec<JobStatus> {
    let named = |i| {
        job(
            &format!("{i}"),
            &format!("Job number {i:02}"),
            JobState::Queued,
            Vec::new(),
        )
    };
    (0..count).map(named).collect()
}

#[test]
fn queue_shows_every_state_in_words() {
    let states = [
        (JobState::Queued, "○ queued"),
        (JobState::Fetching, "● fetching"),
        (JobState::Downloading, "● downloading"),
        (JobState::Checking, "● checking"),
        (JobState::Done, "✓ done"),
        (JobState::Held, "▲ held"),
        (JobState::Rejected, "× rejected"),
        (JobState::Failed, "× failed"),
        (JobState::Cancelled, "× cancelled"),
    ];
    let all = states
        .iter()
        .enumerate()
        .map(|(i, &(state, _))| job(&i.to_string(), "Show", state, files(2)))
        .collect();
    let screen = sized(&listing(all), 100, 40);
    for (_, words) in states {
        shows(&screen, &[words]);
    }
}

#[test]
fn queue_gives_each_job_two_lines_and_the_totals() {
    let mut failed = job("2", "Broken", JobState::Failed, Vec::new());
    failed.job.detail = Some("no peer sent the file list".to_owned());
    let running = job("1", "Show", JobState::Downloading, files(2));
    let screen = sized(&listing(vec![running, failed]), 100, 30);
    shows(
        &screen,
        &[
            " mmagnet ",
            "↓ 1.2 MiB/s  ↑ 50.0 KiB/s ╮",
            "▌ Show",
            "● downloading",
            "45%  6.0 MiB     2 files",
            "↓ 1.2 MiB/s  ↑ 50.0 KiB/s │",
            "no peer sent the file list",
            "Add a",
            "Open ⏎",
            "Files f",
            "Delete d",
            "q quit",
        ],
    );
    hides(&screen, &["c cancel"]);
}

#[test]
fn a_small_window_drops_the_upload_speed_first() {
    let running = job("1", "Show", JobState::Downloading, files(2));
    let screen = sized(&listing(vec![running]), 60, 20);
    shows(
        &screen,
        &[
            "━  45%  6.0 MiB     2 files ",
            "● downloading",
            "↓ 1.2 MiB/s │",
            "q quit",
            // Five buttons leave no room for their key hints.
            "  Add     Open     Files     Delete     Settings  ",
        ],
    );
    assert_eq!(screen.matches("50.0 KiB/s").count(), 1, "{screen}");
}

#[test]
fn an_empty_queue_says_how_to_add() {
    let screen = screen(&App::default());
    shows(
        &screen,
        &["Nothing here yet. Press a to add a torrent.", "Add a"],
    );
    hides(&screen, &["Open", "Delete"]);
}

#[test]
fn long_and_hostile_names_keep_their_extension() {
    let disguised = format!("movie.mp4{}.exe", " ".repeat(200));
    let long = format!("{}.mkv", "long ".repeat(40));
    let wide = format!("{}.iso", "映画".repeat(80));
    let app = listing(
        [HOSTILE, &disguised, &long, &wide]
            .iter()
            .enumerate()
            .map(|(i, name)| job(&i.to_string(), name, JobState::Done, Vec::new()))
            .collect(),
    );
    for (width, height) in [(60, 20), (100, 30)] {
        let screen = sized(&app, width, height);
        shows(&screen, &["Sh[31mow", "movie.mp4 .exe", " .mkv ", ".iso "]);
    }
    let mut app = listing(vec![job(
        "1",
        &long,
        JobState::Held,
        vec![held(0, &disguised, HeldReason::NotAllowlisted, HOSTILE)],
    )]);
    app.open_job();
    shows(
        &sized(&app, 60, 20),
        &["movie.mp4 .exe", "long .mkv ──", "▲ held", "Why: Sh[31mow"],
    );
}

#[test]
fn a_long_queue_scrolls_only_as_far_as_needed() {
    let mut app = listing(jobs(20));
    shows(&sized(&app, 60, 20), &["▌ Job number 00", "Job number 03"]);
    app.move_by(9);
    let screen = sized(&app, 60, 20);
    shows(&screen, &["Job number 06", "▌ Job number 09"]);
    hides(&screen, &["Job number 05", "Job number 10"]);
    // Going back up leaves the rows where they are.
    app.move_by(-1);
    shows(&sized(&app, 60, 20), &["▌ Job number 08", "Job number 09"]);
    app.move_by(-20);
    shows(&sized(&app, 60, 20), &["▌ Job number 00"]);
}

#[test]
fn a_long_file_list_scrolls_to_the_selection() {
    let mut app = listing(vec![job("1", "Show", JobState::Queued, files(30))]);
    app.open_job();
    shows(&sized(&app, 60, 20), &["▌ episode-00.mkv"]);
    app.move_by(29);
    let screen = sized(&app, 60, 20);
    shows(&screen, &["▌ episode-29.mkv", "File: episode-29.mkv"]);
    hides(&screen, &["episode-00.mkv"]);
}

#[test]
fn the_warning_stays_while_a_notice_shows() {
    let mut app = App::default();
    let problem = format!("no background worker: {}\nsee worker.log", "x".repeat(100));
    app.receive(&Request::List, Err(problem));
    for (width, height) in [(60, 20), (100, 30)] {
        shows(
            &sized(&app, width, height),
            &["no background worker: xxx", "see worker.log"],
        );
    }
    app.receive(&Request::List, Ok(Response::Jobs(Vec::new())));
    hides(&screen(&app), &["no background worker"]);
}

#[test]
fn delete_file_question_names_the_file_and_says_it_is_for_good() {
    let files = vec![held(0, "a.exe", HeldReason::NotAllowlisted, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    app.open_job();
    // The smallest window drops the keys from the buttons, not a button.
    shows(
        &sized(&app, 60, 20),
        &["Release     Delete file     Delete"],
    );
    app.ask_delete_file();
    shows(
        &sized(&app, 60, 20),
        &[
            "Delete this file?",
            "File: a.exe",
            "It is removed from quarantine for good.",
            "Keep held Esc",
            "Delete y",
        ],
    );
}

#[test]
fn a_window_that_is_too_small_takes_no_answer() {
    let files = vec![held(0, "a.exe", HeldReason::NotAllowlisted, "x")];
    let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
    app.open_job();
    app.ask_release();
    let mut regions = Regions::default();
    for (width, height) in [(59, 20), (60, 19)] {
        let screen = sized(&app, width, height);
        shows(&screen, &["Enlarge the window to 60x20."]);
        hides(&screen, &["Release"]);
    }
    drawn(&app, &mut regions, 59, 20);
    let press = |code| Event::Key(KeyEvent::from(code));
    let yes = handle(&mut app, &mut regions, &press(KeyCode::Char('y')));
    assert_eq!(yes, None);
    assert!(app.asking());
    handle(&mut app, &mut regions, &press(KeyCode::Esc));
    assert!(!app.asking());
    drawn(&app, &mut regions, 60, 20);
    handle(&mut app, &mut regions, &press(KeyCode::Char('r')));
    assert!(app.asking());
}

#[test]
fn likely_junk_starts_unticked_with_its_note_and_reason() {
    let mut app = picking(&[("film.mkv", true), ("site.nfo", true)]);
    shows(
        &screen(&app),
        &[
            "[x] film.mkv",
            "[ ] site.nfo",
            "likely junk",
            "1 of 2 files",
        ],
    );

    app.move_by(1);
    shows(&screen(&app), &["Likely junk, info file."]);
}

#[test]
fn picker_shows_a_tree_and_keeps_the_end_of_long_names() {
    let disguised = format!("movie.mp4{}.exe", " ".repeat(200));
    let mut app = picking(&[("Season 1/e1.mkv", true), (&disguised, false)]);
    let shown = screen(&app);
    shows(
        &shown,
        &[
            "Choose files: Some Show",
            "▌ [x] ▾ Season 1",
            "    [x] e1.mkv",
            "[ ] movie.mp4 .exe",
            "will be held",
            "1 of 2 files, 1.0 MiB",
            "Back Esc     All a     None n     Download ⏎",
            "←→ fold  Space tick",
        ],
    );
    hides(&shown, &["1 will be held"]);
    shows(&sized(&app, 60, 20), &["Space tick", "Download ⏎"]);

    app.pick_all(true);
    shows(&screen(&app), &["2 of 2 files, 2.0 MiB, 1 will be held"]);
    app.set_folded(true);
    let shown = screen(&app);
    shows(&shown, &["▸ Season 1"]);
    hides(&shown, &["e1.mkv"]);

    app.pick_all(false);
    let shown = screen(&app);
    shows(&shown, &["[ ] ▸ Season 1", "0 of 2 files", "Pick a file"]);
    hides(&shown, &["Download"]);
}

#[test]
fn clicks_tick_rows_and_fold_folders() {
    let mut app = picking(&[("S1/e1.mkv", true), ("b.mkv", true)]);
    let mut regions = Regions::default();
    let mut click = |app: &mut App, text: &str| {
        let buffer = drawn(app, &mut regions, 80, 24);
        let width = text.chars().count();
        let start = (0..buffer.content.len()).find(|&start| {
            let cells = buffer.content[start..].iter().map(|cell| cell.symbol());
            cells.take(width).collect::<String>() == text
        });
        let (column, row) = buffer.pos_of(start.unwrap_or_else(|| panic!("no {text:?}")));
        let mouse = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        handle(app, &mut regions, &Event::Mouse(mouse))
    };
    click(&mut app, "▾ S1");
    hides(&screen(&app), &["e1.mkv"]);
    click(&mut app, "b.mkv");
    shows(&screen(&app), &["1 of 2 files", "[ ] b.mkv"]);
    click(&mut app, "S1");
    shows(&screen(&app), &["0 of 2 files"]);
    // The disabled button does nothing.
    assert_eq!(click(&mut app, "Pick a file"), None);
    assert_eq!(app.notice, None);
    click(&mut app, "All a");
    assert!(click(&mut app, "Download").is_some());
}

#[test]
fn five_thousand_files_draw_at_once() {
    let names: Vec<String> = (0..5000)
        .map(|i| format!("Season {}/episode-{i:04}.mkv", i / 100))
        .collect();
    let files: Vec<(&str, bool)> = names.iter().map(|name| (name.as_str(), true)).collect();
    let start = Instant::now();
    let mut app = picking(&files);
    app.move_by(10_000);
    for _ in 0..10 {
        shows(&screen(&app), &["episode-4999.mkv", "5000 of 5000 files"]);
    }
    // Generous for a debug build on a busy machine.
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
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
            " Show ",
            " ▲ held ",
            "100%",
            "▌ virus.mkv",
            "3.0 MiB × threat",
            "▲ type mismatch",
            "It can never be released.",
            "Why: Trojan:Test",
            "Back Esc",
        ],
    );
    hides(&threat, &["Release r"]);

    app.move_by(1);
    shows(
        &screen(&app),
        &[
            "You can release it.",
            "File: Sh[31mow",
            "Why: looks like pebin",
            "Back Esc     Release r     Delete file x     Delete d",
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
    for (width, height) in [(60, 20), (80, 24)] {
        shows(
            &sized(&app, width, height),
            &[
                "Release this file?",
                "Held: not on the allowlist",
                "File: very-long-",
                ".exe",
                "Why: extension is not on the allowlist",
                "off",
                "Keep held Esc",
                "Release y",
            ],
        );
    }
}

#[test]
fn wide_characters_behind_a_modal_do_not_hide_its_border() {
    for name in ["映画".repeat(80), format!("a{}", "映画".repeat(80))] {
        let files = vec![held(0, &name, HeldReason::NotAllowlisted, "x")];
        let mut app = listing(vec![job("1", "Show", JobState::Held, files)]);
        app.open_job();
        app.ask_release();
        let buffer = drawn(&app, &mut Regions::default(), 80, 24);
        let border = (0..24).filter(|&y| "╭│╰".contains(buffer[(8, y)].symbol()));
        for y in border {
            assert!(Line::from(buffer[(7, y)].symbol()).width() < 2, "row {y}");
        }
    }
}

#[test]
fn add_dialog_and_loading_are_modals_over_the_queue() {
    let mut app = listing(jobs(1));
    app.start_add();
    for c in "magnet:?xt=urn:btih:abc".chars() {
        app.type_char(c);
    }
    for (width, height) in [(60, 20), (100, 30)] {
        shows(
            &sized(&app, width, height),
            &[
                "Job number 00",
                "Add torrent",
                "Paste a magnet link",
                "magnet:?xt=urn:btih:abc▏",
                "Cancel Esc",
                "List files ⏎",
            ],
        );
    }
    app.move_focus(true);
    hides(&screen(&app), &["▏"]);
    assert!(app.submit().is_some());
    shows(&screen(&app), &["Add torrent", "up to 60 s", "Back Esc"]);
}

#[test]
fn the_add_dialog_shows_the_end_of_a_long_link_and_its_problem() {
    let mut app = App::default();
    app.start_add();
    let typed = format!("{}{HOSTILE}.torrent", "folder\\".repeat(40));
    for c in typed.chars() {
        app.type_char(c);
    }
    assert!(app.submit().is_none());
    shows(
        &sized(&app, 60, 20),
        &[
            "folder",
            "Sh[31mow.torrent▏",
            "List files ⏎",
            "torrent file: ",
        ],
    );

    app.start_add();
    for c in "magnet:?x".chars() {
        app.type_char(c);
    }
    let request = app.submit().expect("preview");
    app.receive(&request, Err("no peer sent the file list".to_owned()));
    let screen = sized(&app, 60, 20);
    shows(&screen, &["magnet:?x▏", "no peer sent the file list"]);
    assert_eq!(screen.matches("no peer").count(), 1, "{screen}");
}

#[test]
fn a_long_path_scrolls_to_keep_the_caret_in_sight() {
    let mut app = App::default();
    app.start_add();
    let typed = format!(
        "start\\{}middle{}\\end.torrent",
        "a".repeat(80),
        "b".repeat(80)
    );
    for c in typed.chars() {
        app.type_char(c);
    }
    shows(&sized(&app, 60, 20), &["bbb\\end.torrent▏ "]);
    app.move_caret(Caret::Home);
    let at_start = sized(&app, 60, 20);
    shows(&at_start, &[" ▏start\\aaa"]);
    hides(&at_start, &["end.torrent"]);
    for _ in 0..typed.find("dle").expect("middle") {
        app.move_caret(Caret::Right);
    }
    shows(&sized(&app, 60, 20), &["aaamid▏dlebbb"]);
}

#[test]
fn wide_characters_in_the_field_keep_the_caret_and_the_border() {
    let mut app = App::default();
    app.start_add();
    for c in format!("a{}", "映画".repeat(80)).chars() {
        app.type_char(c);
    }
    for steps in [0, 1, 80, 100] {
        for _ in 0..steps {
            app.move_caret(Caret::Left);
        }
        let buffer = drawn(&app, &mut Regions::default(), 80, 24);
        let row = (0..24).find(|&y| (0..80).any(|x| buffer[(x, y)].symbol() == "▏"));
        let row = row.expect("caret");
        assert_eq!(buffer[(8, row)].symbol(), "│", "{steps}");
        assert_eq!(buffer[(71, row)].symbol(), "│", "{steps}");
    }
}

#[test]
fn job_view_of_a_running_job() {
    let mut running = job("7", "Show", JobState::Downloading, Vec::new());
    running.job.detail = Some("tracker unreachable".to_owned());
    let mut app = listing(vec![running]);
    app.open_job();
    shows(
        &screen(&app),
        &[
            " Show ",
            " ● downloading ",
            "45%",
            "↓ 1.2 MiB/s  ↑ 50.0 KiB/s",
            "tracker unreachable",
            "No file list yet.",
            "Delete d",
        ],
    );
    hides(&screen(&app), &["cancel"]);
    app.ask_delete();
    shows(
        &screen(&app),
        &[
            "Delete this job?",
            "The download stops",
            "Keep Esc",
            "Delete y",
        ],
    );
}

#[test]
fn both_tick_boxes_of_delete_fit_the_smallest_window() {
    let downloads = folder(&["a.torrent"]);
    let done = JobFile {
        index: 0,
        path: vec!["a.mkv".to_owned()],
        size: 1,
        state: FileState::Clean {
            path: "a.mkv".into(),
        },
    };
    let mut status = job("1", &"long name ".repeat(40), JobState::Done, vec![done]);
    status.job.origin = Some(downloads.path().join("a.torrent"));
    let mut app = listing(vec![status]);
    app.ask_delete();
    shows(
        &sized(&app, 60, 20),
        &[
            "Delete this job?",
            "[ ] Also move 1 file from",
            "[x] Also move the .torrent file to the Recycle Bin",
            "Keep Esc",
            "Delete y",
        ],
    );
}

#[test]
fn delete_question_says_what_is_lost() {
    let file = |index: usize| JobFile {
        index,
        path: vec![format!("{index}.mkv")],
        size: 1,
        state: FileState::Clean {
            path: format!("{index}.mkv").into(),
        },
    };
    let mut files: Vec<JobFile> = (0..12).map(file).collect();
    files.push(held(12, "a.exe", HeldReason::NotAllowlisted, "x"));
    files.push(held(13, "b.exe", HeldReason::Threat, "x"));
    files.push(held(14, "c.exe", HeldReason::Missing, "x"));
    let mut app = listing(vec![job("1", HOSTILE, JobState::Held, files)]);
    app.ask_delete();
    shows(
        &screen(&app),
        &[
            "Sh[31mow",
            "2 held files are deleted for good.",
            "[ ] Also move 12 files from Downloads to the Recycle Bin",
            "Keep Esc",
            "Delete y",
        ],
    );
    hides(&screen(&app), &["download stops"]);
    shows(
        &sized(&app, 60, 20),
        &["[ ] Also move 12 files", "Recycle Bin"],
    );
}
