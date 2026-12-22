//! The tick box of the delete question for the .torrent file that a job was added from.

use std::path::Path;

use super::super::super::fixtures::folder;
use super::*;

/// The delete question for a job added from this file.
fn asking(origin: Option<&Path>, files: Vec<JobFile>) -> App {
    let mut status = job("1", "Show", JobState::Done, files);
    status.job.origin = origin.map(Path::to_owned);
    let mut app = listing(vec![status]);
    app.ask_delete();
    app
}

/// What each tick box stands for, and whether it is ticked.
fn boxes(app: &App) -> Vec<(AlsoRemove, bool)> {
    let dialog = app.dialog.as_ref().expect("question");
    let boxes = dialog.modal.tick_boxes.iter();
    boxes
        .map(|tick_box| (tick_box.what, tick_box.ticked))
        .collect()
}

fn request(downloads: bool, torrent: bool) -> Option<Request> {
    Some(Request::Delete {
        id: "1".to_owned(),
        downloads,
        torrent,
    })
}

#[test]
fn there_is_no_box_without_a_file_to_remove() {
    let downloads = folder(&[]);
    // A magnet link or an old job, then a file that is gone.
    let gone = downloads.path().join("gone.torrent");
    for origin in [None, Some(gone.as_path())] {
        let mut app = asking(origin, Vec::new());
        assert_eq!(boxes(&app), [], "{origin:?}");
        assert_eq!(app.confirm(), request(false, false), "{origin:?}");
    }
}

#[test]
fn the_box_of_the_torrent_file_starts_ticked_each_time() {
    let downloads = folder(&["a.torrent"]);
    let origin = downloads.path().join("a.torrent");
    let mut app = asking(Some(&origin), Vec::new());
    assert_eq!(boxes(&app), [(AlsoRemove::Torrent, true)]);
    app.toggle_tick(0);
    assert_eq!(app.confirm(), request(false, false));

    app.ask_delete();
    assert_eq!(app.confirm(), request(false, true));
}

#[test]
fn each_box_toggles_alone_and_both_values_are_sent() {
    let downloads = folder(&["a.torrent"]);
    let origin = downloads.path().join("a.torrent");
    for (toggled, expected) in [
        (&[][..], request(false, true)),
        (&[0], request(true, true)),
        (&[1], request(false, false)),
        (&[0, 1], request(true, false)),
    ] {
        let mut app = asking(Some(&origin), vec![delivered(0, "a.mkv")]);
        assert_eq!(
            boxes(&app),
            [(AlsoRemove::Downloads, false), (AlsoRemove::Torrent, true)]
        );
        for &index in toggled {
            app.toggle_tick(index);
        }
        assert_eq!(app.confirm(), expected, "{toggled:?}");
    }
}
