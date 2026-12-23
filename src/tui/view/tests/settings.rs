use rsmagnet::settings::{Saved, WorkerUpdate};

use super::super::super::fixtures::config;
use super::*;

#[test]
fn the_modal_and_its_problem_fit_the_smallest_window() {
    let mut app = App::default();
    app.show_settings(Ok(config(100, 2)));
    let Screen::Settings(dialog) = &mut app.screen else {
        panic!("no settings");
    };
    dialog.problem = Some("x".repeat(400));
    for (width, height) in [(60, 20), (100, 30)] {
        shows(
            &sized(&app, width, height),
            &[
                " Settings ",
                "Upload limit (KiB/s, at least 16)",
                " 100▏",
                "Downloads at once (at least 1)",
                " 2 ",
                "xxxx",
                "Cancel Esc",
                "Save ⏎",
            ],
        );
    }
}

#[test]
fn every_button_of_the_queue_fits_the_smallest_window() {
    let app = listing(vec![job("1", "Show", JobState::Queued, files(1))]);
    shows(
        &sized(&app, 60, 20),
        &[
            "  Add  ",
            "  Open  ",
            "  Files  ",
            "  Delete  ",
            "  Settings  ",
        ],
    );
    shows(&screen(&app), &["Settings s"]);
    shows(&screen(&App::default()), &["Add a", "Settings s"]);
}

#[test]
fn a_change_the_worker_did_not_take_says_both_in_the_smallest_window() {
    let mut app = App::default();
    app.settings_saved(Ok(Saved {
        config: config(200, 3),
        worker: WorkerUpdate::NotTaken("the running worker is an older version".to_owned()),
    }));
    shows(
        &sized(&app, 60, 20),
        &["upload limit 200 KiB/s, 3 downloads", "older version"],
    );
}
