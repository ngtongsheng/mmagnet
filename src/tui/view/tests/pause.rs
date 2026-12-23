use ratatui::style::Color;
use rsmagnet::worker::queue::PauseReason;

use super::*;

const STALLED: &str = "connected to 3 peers, but none has a complete copy";

fn paused(reason: PauseReason) -> App {
    let mut status = job("1", "Show", JobState::Queued, files(2));
    status.job.paused = Some(reason);
    status.waiting = Some(reason.to_string());
    listing(vec![status])
}

fn stalled() -> App {
    let mut status = job("1", "Show", JobState::Downloading, files(2));
    status.waiting = Some(STALLED.to_owned());
    listing(vec![status])
}

/// The colour of the state word.
fn word_colour(app: &App) -> Color {
    let buffer = drawn(app, &mut Regions::default(), 80, 24);
    let mark = buffer.content.iter().position(|cell| cell.symbol() == "‖");
    buffer.content[mark.expect("pause mark") + 2].fg
}

#[test]
fn a_paused_job_says_so_in_the_queue_and_in_its_view() {
    for (reason, words, colour) in [
        (PauseReason::User, "paused until you resume it", theme::DIM),
        (
            PauseReason::DiskFull,
            "paused because the disk is",
            theme::HELD,
        ),
    ] {
        let mut app = paused(reason);
        for width in [60, 100] {
            let screen = sized(&app, width, 24);
            // The narrow queue cuts the long reason; the job view below wraps it.
            shows(&screen, &["‖ paused", words]);
            hides(&screen, &["queued", "━"]);
        }
        assert_eq!(word_colour(&app), colour);

        app.open_job();
        for width in [60, 100] {
            let screen = sized(&app, width, 24);
            shows(&screen, &["‖ paused", words, "Resume p"]);
            hides(&screen, &["queued"]);
        }
        assert_eq!(word_colour(&app), colour);
    }
}

#[test]
fn a_stalled_download_shows_its_percent_and_reason_instead_of_the_bar() {
    let mut app = stalled();
    for width in [60, 100] {
        let screen = sized(&app, width, 24);
        shows(
            &screen,
            &["● downloading", "45%  connected to 3 peers, but"],
        );
        shows(&screen, &["a complete copy"]);
        // Only the totals in the title are left of the speeds.
        hides(&screen, &["━", "2 files"]);
        assert_eq!(screen.matches("1.2 MiB/s").count(), 1, "{screen}");
    }

    app.open_job();
    for width in [60, 100] {
        let screen = sized(&app, width, 24);
        shows(&screen, &["45%", "━", STALLED, "Pause p"]);
    }
}

#[test]
fn a_hostile_reason_is_cleaned_and_cut() {
    let mut app = stalled();
    app.jobs[0].waiting = Some(format!("{HOSTILE} {}end", "x".repeat(200)));
    let screen = sized(&app, 60, 20);
    shows(&screen, &["45%  Sh[31mow", "…", "xend"]);
}

#[test]
fn the_queue_has_a_pause_button_only_where_all_buttons_fit() {
    let app = stalled();
    let narrow = sized(&app, 60, 20);
    shows(
        &narrow,
        &["  Add     Open     Files     Delete     Settings  "],
    );
    hides(&narrow, &["Pause"]);
    shows(&sized(&app, 100, 24), &["Open ⏎", "Pause p", "Files f"]);
    shows(&sized(&paused(PauseReason::User), 100, 24), &["Resume p"]);

    // A job without a file list has one button less, so Pause fits.
    let fetching = listing(vec![job("1", "Show", JobState::Fetching, Vec::new())]);
    shows(&sized(&fetching, 60, 20), &["Open     Pause     Delete"]);

    let done = listing(vec![job("1", "Show", JobState::Done, files(1))]);
    hides(&sized(&done, 100, 24), &["Pause", "Resume"]);
}
