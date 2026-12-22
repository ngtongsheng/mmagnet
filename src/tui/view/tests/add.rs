use std::path::PathBuf;

use super::*;

/// The add dialog with these files, without a folder behind them.
fn listed(names: &[String]) -> App {
    let mut app = App::default();
    app.start_add();
    let Screen::Add(dialog) = &mut app.screen else {
        panic!("no add dialog");
    };
    dialog.found = names.iter().map(PathBuf::from).collect();
    app
}

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("show-{i:03}.torrent")).collect()
}

#[test]
fn the_files_show_under_the_field_in_every_window() {
    for (width, height) in [(60, 20), (100, 30)] {
        for count in [0, 3, 100] {
            let screen = sized(&listed(&numbered(count)), width, height);
            shows(&screen, &["Add torrent", "▏", "Cancel Esc", "List files ⏎"]);
            let rows = screen.matches("show-").count();
            match count {
                0 => shows(&screen, &["No .torrent files in Downloads."]),
                _ => {
                    // The first of them is selected.
                    shows(&screen, &["▌ show-000.torrent"]);
                    hides(&screen, &["No .torrent files"]);
                    assert_eq!(rows, count.min(8), "{screen}");
                }
            }
        }
    }
}

#[test]
fn the_list_gives_way_to_a_problem_and_scrolls() {
    let mut app = listed(&numbered(100));
    app.notice = Some("x".repeat(400));
    let screen = sized(&app, 60, 20);
    shows(&screen, &["show-005.torrent", "Cancel Esc", "List files ⏎"]);
    hides(&screen, &["show-006.torrent"]);

    app.notice = None;
    app.move_by(99);
    let screen = sized(&app, 60, 20);
    shows(&screen, &["show-092.torrent", "▌ show-099.torrent"]);
    hides(&screen, &["show-091.torrent"]);
}

#[test]
fn long_and_hostile_file_names_keep_their_extension() {
    let names = [
        format!("{HOSTILE}.torrent"),
        format!("movie.mp4{}.exe.torrent", " ".repeat(200)),
        format!("{}end.torrent", "long ".repeat(40)),
        format!("{}wide.torrent", "映画".repeat(80)),
    ];
    for (width, height) in [(60, 20), (100, 30)] {
        let screen = sized(&listed(&names), width, height);
        shows(
            &screen,
            &["Sh[31mow", "movie.mp4 .exe.torrent", "end.torrent"],
        );
        shows(&screen, &[".torrent"]);
        assert_eq!(screen.matches('…').count(), 2, "{screen}");
    }
}

#[test]
fn the_selection_dims_while_enter_would_not_take_it() {
    let look = |app: &App| {
        let buffer = drawn(app, &mut Regions::default(), 80, 24);
        let mark = buffer.content.iter().find(|cell| cell.symbol() == "▌");
        let mark = mark.expect("mark");
        (mark.fg, mark.bg)
    };
    let mut app = listed(&numbered(2));
    let lit = (theme::ACCENT, theme::SELECTED);
    let dim = (theme::DIM, theme::MODAL);
    assert_eq!(look(&app), lit);
    app.type_char('m');
    assert_eq!(look(&app), dim);
    app.erase();
    assert_eq!(look(&app), lit);
    // The focus is on Cancel.
    app.move_focus(false);
    app.move_focus(false);
    assert_eq!(look(&app), dim);
}
