use mmagnet::worker::ipc::{Preview, PreviewFile, WebPreview};
use tempfile::TempDir;

use super::*;

fn downloads() -> TempDir {
    let folder = tempfile::tempdir().expect("temp dir");
    fs::create_dir(folder.path().join("inner")).expect("folder");
    for name in ["a.torrent", "note.txt", "inner/b.torrent"] {
        fs::write(folder.path().join(name), "x").expect("file");
    }
    folder
}

#[test]
fn only_a_name_from_the_scan_names_a_file() {
    let downloads = downloads();
    let folder = downloads.path();
    assert_eq!(
        suggestion_path(folder, &[], "a.torrent"),
        Ok(folder.join("a.torrent"))
    );
    let full = folder.join("a.torrent").display().to_string();
    for name in [
        "inner/b.torrent",
        "inner\\b.torrent",
        "./a.torrent",
        "../a.torrent",
        &full,
        "b.torrent",
        "note.txt",
        "",
    ] {
        assert!(suggestion_path(folder, &[], name).is_err(), "{name}");
    }
}

#[test]
fn an_old_token_adds_nothing() {
    let open = OpenPreview::default();
    let magnet = |link: &str| Source::Magnet(link.to_owned());

    let slow = open.begin();
    let quick = open.begin();
    open.keep(quick, Held::Torrent(magnet("magnet:?quick"), None));
    // The answer of the earlier request comes last.
    open.keep(slow, Held::Torrent(magnet("magnet:?slow"), None));

    assert!(open.add_request(slow, vec![0]).is_err());
    assert_eq!(
        open.add_request(quick, vec![0]),
        Ok(Request::Add {
            source: magnet("magnet:?quick"),
            files: Some(vec![0]),
            origin: None,
        })
    );

    open.begin();
    assert!(open.add_request(quick, vec![0]).is_err());
}

#[test]
fn the_answers_to_the_page_hold_no_path() {
    let downloads = downloads();
    let folder = downloads.path().display().to_string();

    let listed = suggestions_in(downloads.path(), &[]);
    let listed = serde_json::to_value(listed).expect("serialize");
    assert_eq!(listed[0]["name"], "a.torrent");
    assert_eq!(listed.as_array().map(Vec::len), Some(1));

    let problem = read_source(&downloads.path().join("gone.torrent")).expect_err("no file");
    assert!(problem.starts_with("gone.torrent is not"), "{problem}");
    assert!(!problem.contains(&folder), "{problem}");

    let preview = Preview {
        name: "film\u{202E}".to_owned(),
        info_hash: "ab".repeat(20),
        files: vec![PreviewFile {
            index: 2,
            path: vec!["cd1".to_owned(), "film.mkv".to_owned()],
            size: 7,
            allowlisted: true,
        }],
    };
    let config = Config::load().expect("config");
    let answer = PreviewAnswer {
        token: 1,
        shown: Shown::Torrent(offer(preview, &config)),
    };
    let mut answer = serde_json::to_value(answer).expect("serialize");
    assert!(answer["freeBytes"].take().is_number());
    assert_eq!(
        answer,
        serde_json::json!({
            "token": 1,
            "name": "film",
            "files": [{ "index": 2, "name": "cd1/film.mkv", "size": 7, "allowlisted": true }],
            "freeBytes": null,
        })
    );
}

const LINK: &str = "https://example.org/a/manual.pdf?key=secret";

fn found(name: &str) -> WebPreview {
    WebPreview {
        name: name.to_owned(),
        size: 7,
        allowlisted: false,
    }
}

#[test]
fn a_web_download_is_added_with_the_kept_link_name_and_size() {
    let open = OpenPreview::default();
    let token = open.begin();
    open.keep(
        token,
        Held::Web(web::taken(LINK.to_owned(), found("a\u{202E}b")).0),
    );
    let added = |sha256| {
        Ok(Request::AddWeb {
            url: LINK.to_owned(),
            name: "a\u{202E}b".to_owned(),
            size: 7,
            sha256,
        })
    };

    assert_eq!(open.add_web_request(token, " "), added(None));
    let typed = format!("SHA256:{}", "AB".repeat(32));
    assert_eq!(
        open.add_web_request(token, &typed),
        added(Some("ab".repeat(32)))
    );
    let refused = open.add_web_request(token, "abc").expect_err("no hash");
    assert!(refused.contains("not a SHA-256"), "{refused}");
    assert!(open.add_request(token, vec![0]).is_err());

    open.begin();
    assert!(open.add_web_request(token, "").is_err());
}

#[test]
fn a_torrent_is_not_added_as_a_web_download() {
    let open = OpenPreview::default();
    let token = open.begin();
    let magnet = Source::Magnet("magnet:?a".to_owned());
    open.keep(token, Held::Torrent(magnet, None));

    assert!(open.add_web_request(token, "").is_err());
}

#[test]
fn the_answer_for_a_web_link_holds_no_link_and_a_plain_name() {
    let (_, offered) = web::taken(LINK.to_owned(), found("a\u{202E}b\n.pdf"));
    let answer = PreviewAnswer {
        token: 3,
        shown: Shown::Web(offered),
    };

    assert_eq!(
        serde_json::to_value(answer).expect("serialize"),
        serde_json::json!({
            "token": 3,
            "kind": "web",
            "name": printable("a\u{202E}b\n.pdf"),
            "size": 7,
            "allowlisted": false,
        })
    );
}

#[test]
fn a_link_to_a_torrent_file_is_no_web_download() {
    let target = |text: &str| Target::Path(PathBuf::from(text));

    assert_eq!(web::link(&target(LINK)), Some(LINK.to_owned()));
    assert_eq!(
        web::link(&target("https://example.org/a.torrent?k=1")),
        None
    );
    assert_eq!(web::link(&target("C:\\a\\x.torrent")), None);
}

#[test]
fn quotes_around_a_path_are_taken_off() {
    assert_eq!(
        typed_path("  \"C:\\a b\\x.torrent\" "),
        Ok(PathBuf::from("C:\\a b\\x.torrent"))
    );
    assert!(typed_path(" \"\" ").is_err());
}
