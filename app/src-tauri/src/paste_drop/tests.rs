use std::fs;

use super::*;

/// A folder with two .torrent files, a text file and a folder named like a torrent.
fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("folder");
    for name in ["a\u{202E}.TORRENT", "b.torrent", "c.txt"] {
        fs::write(folder.path().join(name), "d").expect("file");
    }
    fs::create_dir(folder.path().join("d.torrent")).expect("folder");
    folder
}

#[test]
fn a_drop_takes_exactly_one_torrent_file() {
    let folder = folder();
    let path = |name: &str| folder.path().join(name);
    assert!(droppable(&[path("b.torrent")]).is_ok());
    assert!(droppable(&[path("a\u{202E}.TORRENT")]).is_ok());
    for paths in [
        vec![path("a\u{202E}.TORRENT"), path("b.torrent")],
        vec![path("c.txt")],
        vec![path("d.torrent")],
        vec![folder.path().to_owned()],
        vec![path("gone.torrent")],
    ] {
        assert_eq!(droppable(&paths), Err(ONE_FILE), "{paths:?}");
    }
}

#[test]
fn the_page_learns_a_printable_name_and_never_a_path() {
    let folder = folder();
    let inside = folder.path().file_name().expect("name").to_string_lossy();
    let path = folder.path().join("a\u{202E}.TORRENT");
    let told = drag(std::slice::from_ref(&path)).expect("drag");
    assert_eq!(told.file.as_deref(), Some("a.TORRENT"));

    let refused = drag(&[folder.path().to_owned()]).expect("drag");
    assert_eq!(refused.file, None);
    assert!(drag(&[]).is_none());

    let clicked = Clicked::default();
    clicked.put(
        droppable(&[path]).map(|path| Target::Path(path.to_owned())),
        true,
    );
    let click = serde_json::to_string(&clicked.newest()).expect("json");
    for answer in [serde_json::to_string(&told).expect("json"), click] {
        assert!(!answer.contains(&*inside), "{answer}");
    }
}

#[test]
fn a_copied_file_is_taken_up_to_the_limit() {
    let mut torrent = vec![b'd'; MAX_TORRENT_BYTES];
    assert!(matches!(copied(&torrent), Ok(Target::Torrent(_))));
    torrent.push(b'e');
    assert_eq!(copied(&torrent), Err(TOO_LARGE));
    for other in [&b""[..], b"MZ\x90", b"magnet:?x"] {
        assert_eq!(copied(other), Err(pasted::REFUSED));
    }
}

#[test]
fn a_pasted_web_link_is_taken_and_a_clicked_one_is_not() {
    let link = "https://example.org/manual.pdf";
    let quoted = format!(" \"{link}\" ");
    assert_eq!(pasted_target(&quoted), Ok(Target::Path(link.into())));
    assert_eq!(pasted_target("http://example.org/a"), Err(pasted::REFUSED));

    let clicked = Clicked::default();
    let line = ["magnet", "open", "--", link].map(std::ffi::OsString::from);
    assert!(clicked.take(&line));
    let click = serde_json::to_value(clicked.newest()).expect("json");
    assert!(click["refused"].is_string(), "{click}");
}
