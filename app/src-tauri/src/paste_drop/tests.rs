use std::fs;

use super::*;
use crate::clicked::{Handed, MOST_AT_ONCE};

/// A folder with two .torrent files, a text file and a folder named like a torrent.
fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("folder");
    for name in ["a\u{202E}.TORRENT", "b.torrent", "c.txt"] {
        fs::write(folder.path().join(name), "d").expect("file");
    }
    fs::create_dir(folder.path().join("d.torrent")).expect("folder");
    folder
}

fn several(torrents: Vec<Target>, left_out: usize) -> Result<Target, &'static str> {
    Ok(Target::Several(Handed { torrents, left_out }))
}

#[test]
fn a_drop_takes_the_torrent_files_and_counts_the_rest() {
    let folder = folder();
    let path = |name: &str| folder.path().join(name);
    let (a, b) = (path("a\u{202E}.TORRENT"), path("b.torrent"));
    let target = |path: &PathBuf| Target::Path(path.clone());
    for one in [&a, &b] {
        assert_eq!(dropped(std::slice::from_ref(one)), Ok(target(one)));
    }
    assert_eq!(
        dropped(&[a.clone(), b.clone()]),
        several(vec![target(&a), target(&b)], 0)
    );
    let mixed = [path("c.txt"), a.clone(), path("d.torrent"), b.clone()];
    assert_eq!(dropped(&mixed), several(vec![target(&a), target(&b)], 2));
    // What was left out can be told only in a list.
    assert_eq!(
        dropped(&[b.clone(), path("c.txt")]),
        several(vec![target(&b)], 1)
    );
    for paths in [
        vec![path("c.txt")],
        vec![path("d.torrent")],
        vec![folder.path().to_owned()],
        vec![path("gone.torrent")],
    ] {
        assert_eq!(dropped(&paths), Err(NO_TORRENT_FILE), "{paths:?}");
    }
}

#[test]
fn a_drag_tells_how_many_torrent_files_it_holds() {
    let folder = folder();
    let told = |names: &[&str]| {
        let paths: Vec<PathBuf> = names.iter().map(|name| folder.path().join(name)).collect();
        serde_json::to_value(drag(&paths)).expect("json")
    };
    assert_eq!(
        told(&["a\u{202E}.TORRENT", "c.txt", "b.torrent"]),
        serde_json::json!({ "file": null, "several": 2 })
    );
    assert_eq!(
        told(&["b.torrent", "c.txt"]),
        serde_json::json!({ "file": "b.torrent" })
    );
    assert_eq!(told(&["c.txt"]), serde_json::json!({ "file": null }));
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

#[test]
fn each_pasted_line_is_a_torrent_and_the_rest_is_counted() {
    let hash = "ab".repeat(20);
    let file = std::env::temp_dir().join("x.torrent");
    let linked = "https://example.org/y.torrent?key=1";
    let text = format!(
        "magnet:?xt=urn:btih:{hash}\r\n\r\n{hash}\n\"{}\"\n{linked}\nhttps://example.org/film.mp4\nhello\n",
        file.display()
    );
    let magnet = Target::Path(format!("magnet:?xt=urn:btih:{hash}").into());
    let torrents = vec![
        magnet.clone(),
        magnet.clone(),
        Target::Path(file),
        Target::Path(linked.into()),
    ];
    assert_eq!(pasted_target(&text), several(torrents, 2));

    assert_eq!(pasted_target(&format!("\n{hash}\r\n\n")), Ok(magnet));
    for nothing in [
        "hello\nworld",
        "https://example.org/a\nhttps://example.org/b",
    ] {
        assert_eq!(pasted_target(nothing), Err(pasted::REFUSED));
    }
}

#[test]
fn at_most_fifty_go_in_one_go() {
    let lines = |count: usize| format!("{}\n", "ab".repeat(20)).repeat(count);
    assert!(matches!(
        pasted_target(&lines(MOST_AT_ONCE)),
        Ok(Target::Several(handed)) if handed.torrents.len() == MOST_AT_ONCE
    ));
    // What is left out does not count.
    assert!(pasted_target(&format!("{}hello", lines(MOST_AT_ONCE))).is_ok());
    let refused = pasted_target(&lines(MOST_AT_ONCE + 1)).expect_err("too many");
    assert!(refused.contains("at most 50"), "{refused}");
}

#[test]
fn several_copied_files_come_in_one_body() {
    // The same bytes as in `copied-files.test.ts`.
    let body = [2, 0, 0, 0, b'd', b'e', 0, 0, 0, 0, 1, 0, 0, 0, b'd'];
    let files = split_files(&body).expect("files");
    assert_eq!(files, [&b"de"[..], b"", b"d"]);
    let torrent = |bytes: &[u8]| Target::Torrent(bytes.to_vec());
    assert_eq!(
        copied_files(&files),
        several(vec![torrent(b"de"), torrent(b"d")], 1)
    );
    assert_eq!(copied_files(&[b"", b"MZ"]), Err(pasted::REFUSED));
    for broken in [&body[..3], &body[..5], &[255, 255, 255, 255, b'd']] {
        assert_eq!(split_files(broken), None);
    }
}
