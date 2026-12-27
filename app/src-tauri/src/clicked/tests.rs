use super::*;

fn command_line(arguments: &[&str]) -> Vec<OsString> {
    let program = r"C:\Apps\Magnet.exe";
    [&[program], arguments]
        .concat()
        .iter()
        .map(OsString::from)
        .collect()
}

/// The click that a start with these arguments behind `open --` leaves.
fn click(arguments: &[&str]) -> Click {
    let clicked = Clicked::default();
    assert!(clicked.take(&command_line(&[&["open", "--"], arguments].concat())));
    clicked.newest().expect("a click")
}

#[test]
fn a_link_and_a_file_are_kept_as_they_came() {
    let file = std::env::temp_dir()
        .join("a %1 & b.torrent")
        .display()
        .to_string();
    for (argument, magnet) in [
        ("magnet:?xt=urn:btih:aa&dn=ok", true),
        ("magnet:?x & calc %PATH% ^ | whoami", true),
        ("magnet:?x -- worker ", true),
        (&*file, false),
    ] {
        let clicked = Clicked::default();
        assert!(clicked.take(&command_line(&["open", "--", argument])));
        let expected = Click {
            number: 1,
            magnet,
            refused: None,
            deliberate: false,
        };
        assert_eq!(clicked.newest(), Some(expected), "{argument}");
        assert_eq!(clicked.target(1), Ok(Target::Path(PathBuf::from(argument))));
    }
}

#[test]
fn a_hostile_argument_is_refused_with_a_reason_that_does_not_quote_it() {
    let cases: [&[&str]; 15] = [
        &[],
        &["magnet:?x", "--json", ""],
        &["magnet:?x", r"\\evil\share\a.torrent"],
        &["magnet:?x", "--", "worker", ""],
        &["magnet:?x", "&", "calc", "&", ""],
        &["magnet:?x", "magnet:?y"],
        &["magnet:?x\""],
        &["magnet:?x\n--json"],
        &["MAGNET:?x\u{1b}[2J"],
        &["a.torrent"],
        &[r"C:a.torrent"],
        &[r"C:\a.exe"],
        &["--json"],
        &[""],
        &["http://example.com/a.torrent"],
    ];
    for arguments in cases {
        let refused = click(arguments).refused.expect("refused");
        assert!(refused.starts_with("Refused: "), "{arguments:?}: {refused}");
        for argument in arguments.iter().filter(|argument| argument.len() > 2) {
            assert!(!refused.contains(argument), "{refused}");
        }
    }
}

#[test]
fn a_start_that_is_no_click_leaves_the_last_one() {
    let clicked = Clicked::default();
    assert_eq!(clicked.newest(), None);
    let cases: [&[&str]; 7] = [
        &[],
        &["open"],
        &["open", "magnet:?x"],
        &["magnet:?x"],
        &["--", "open", "--", "magnet:?x"],
        &["worker", "open", "--", "magnet:?x"],
        &["OPEN", "--", "magnet:?x"],
    ];
    for arguments in cases {
        assert!(!clicked.take(&command_line(arguments)), "{arguments:?}");
    }
    assert!(!clicked.take(&[]));
    assert_eq!(clicked.newest(), None);
    assert!(clicked.target(0).is_err());
}

#[test]
fn a_notification_names_a_job_which_is_told_once() {
    // Whether the queue has the job is for the page: a known and an unknown id arrive the same way.
    for id in ["0a1b2c3d", "ffffffff"] {
        let clicked = Clicked::default();
        assert!(clicked.take(&command_line(&["show", id])));
        assert_eq!(clicked.take_show().as_deref(), Some(id));
        assert_eq!(clicked.take_show(), None);
        // Nothing to open comes with it.
        assert_eq!(clicked.newest(), None);
    }
}

#[test]
fn a_malformed_id_is_no_click() {
    let cases: [&[&str]; 9] = [
        &["show"],
        &["show", ""],
        &["show", "0A1B2C3D"],
        &["show", "0a1b2c3"],
        &["show", "0a1b2c3d4"],
        &["show", r"..\..\ab"],
        &["show", r"C:\a.exe"],
        &["show", "0a1b2c3d", "magnet:?x"],
        &["SHOW", "0a1b2c3d"],
    ];
    let clicked = Clicked::default();
    for arguments in cases {
        assert!(!clicked.take(&command_line(arguments)), "{arguments:?}");
    }
    assert_eq!(clicked.take_show(), None);
    assert_eq!(clicked.newest(), None);
}

#[test]
fn a_notification_leaves_an_open_click_as_it_is() {
    let clicked = Clicked::default();
    clicked.take(&command_line(&["open", "--", "magnet:?x"]));
    clicked.take(&command_line(&["show", "0a1b2c3d"]));
    assert_eq!(clicked.newest().map(|click| click.number), Some(1));
    assert_eq!(
        clicked.target(1),
        Ok(Target::Path(PathBuf::from("magnet:?x")))
    );
}

#[test]
fn the_newest_click_wins_and_is_told_once() {
    let clicked = Clicked::default();
    for link in ["magnet:?old", "magnet:?new"] {
        clicked.take(&command_line(&["open", "--", link]));
    }
    assert_eq!(clicked.newest().map(|click| click.number), Some(2));
    assert_eq!(clicked.newest(), None);
    assert!(clicked.target(1).is_err());
    assert_eq!(
        clicked.target(2),
        Ok(Target::Path(PathBuf::from("magnet:?new")))
    );

    clicked.take(&command_line(&["open", "--", "magnet:?x", ""]));
    assert!(clicked.newest().expect("a click").refused.is_some());
    assert!(clicked.target(3).is_err());
}

#[test]
fn what_is_pasted_or_dropped_needs_no_guard() {
    let clicked = Clicked::default();
    clicked.put(Ok(Target::Torrent(b"d".to_vec())), true);
    let expected = Click {
        number: 1,
        magnet: false,
        refused: None,
        deliberate: true,
    };
    assert_eq!(clicked.newest(), Some(expected));
    assert_eq!(clicked.target(1), Ok(Target::Torrent(b"d".to_vec())));
}

#[test]
fn several_torrents_are_one_click() {
    let torrents = vec![
        Target::Path("magnet:?x".into()),
        Target::Torrent(b"d".to_vec()),
    ];
    let several = Target::of(torrents, 1, "nothing").expect("torrents");
    let clicked = Clicked::default();
    clicked.put(Ok(several.clone()), true);
    let click = clicked.newest().expect("a click");
    // It has no wait of its own: each link has one later.
    assert_eq!((click.magnet, click.refused), (false, None));
    assert_eq!(clicked.target(click.number), Ok(several));
}

#[test]
fn one_torrent_alone_is_no_list_and_none_is_refused() {
    let one = Target::Torrent(b"d".to_vec());
    assert_eq!(Target::of(vec![one.clone()], 0, "nothing"), Ok(one.clone()));
    assert!(matches!(
        Target::of(vec![one], 1, "nothing"),
        Ok(Target::Several(_))
    ));
    assert_eq!(Target::of(Vec::new(), 3, "nothing"), Err("nothing"));
}
