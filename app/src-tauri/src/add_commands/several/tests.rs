use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use mmagnet::config::Config;
use mmagnet::worker::ipc::PreviewFile;
use mmagnet::worker::queue::Job;

use super::*;
use crate::add_commands::{PreviewAnswer, Shown};

/// The bytes of a .torrent file; another letter is another torrent.
fn torrent(name: char) -> Vec<u8> {
    format!(
        "d4:infod6:lengthi1e4:name1:{name}12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee"
    )
    .into_bytes()
}

fn magnet(byte: &str) -> Target {
    Target::Path(
        format!(
            "magnet:?xt=urn:btih:{}&dn=My+film%20{byte}",
            byte.repeat(20)
        )
        .into(),
    )
}

fn linked(name: &str) -> Target {
    Target::Path(format!("https://example.org/private/{name}.torrent?key=secret").into())
}

fn copied(name: char) -> Target {
    Target::Torrent(torrent(name))
}

/// A new review of these, kept as the newest request.
fn opened_review(open: &OpenPreview, torrents: Vec<Target>) -> (u64, Listed) {
    let token = open.begin();
    let (review, listed) = review(Handed {
        torrents,
        left_out: 0,
    });
    open.keep(token, Held::Several(review));
    (token, listed)
}

fn preview() -> Preview {
    Preview {
        name: "film".to_owned(),
        info_hash: "ab".repeat(20),
        files: vec![PreviewFile {
            index: 0,
            path: vec!["film.mkv".to_owned()],
            size: 7,
            allowlisted: true,
        }],
    }
}

/// A worker with an empty queue that lists every torrent and fetches `a` for every link.
fn worker(request: &Request) -> Result<Response, String> {
    match request {
        Request::Preview { .. } => Ok(Response::Preview(preview())),
        Request::List => Ok(Response::Jobs(Vec::new())),
        Request::FetchTorrent { .. } => Ok(Response::Torrent(torrent('a'))),
        Request::Add { .. } => Ok(Response::Added { id: "1".to_owned() }),
        other => Err(format!("not expected: {other:?}")),
    }
}

fn twin_of(open: &OpenPreview, token: u64, entry: usize) -> Option<usize> {
    list(open, token, entry, &worker).expect("list").2
}

fn picks(entries: &[usize]) -> Vec<Pick> {
    let pick = |&entry| Pick {
        entry,
        files: vec![0],
    };
    entries.iter().map(pick).collect()
}

#[test]
fn an_invalid_file_among_good_ones_fails_alone_and_no_answer_holds_a_folder_or_link() {
    let folder = tempfile::tempdir().expect("folder");
    let path = |name: &str| folder.path().join(name);
    fs::write(path("good\u{202E}.torrent"), torrent('a')).expect("file");
    let open = OpenPreview::default();
    let (token, listed) = opened_review(
        &open,
        vec![
            Target::Path(path("good\u{202E}.torrent")),
            Target::Path(path("gone.torrent")),
            magnet("cd"),
            Target::Path(format!("magnet:?xt=urn:btih:{}", "ef".repeat(20)).into()),
            linked("more"),
            copied('b'),
        ],
    );
    let answer = PreviewAnswer {
        token,
        shown: Shown::Several(listed),
    };
    let opened = serde_json::to_value(answer).expect("json");
    assert_eq!(
        opened,
        serde_json::json!({
            "token": token,
            "kind": "several",
            "entries": [
                { "entry": 0, "name": "good.torrent" },
                { "entry": 1, "name": "gone.torrent" },
                { "entry": 2, "name": "My film cd" },
                { "entry": 3, "name": "Magnet link efefefef" },
                { "entry": 4, "name": "more.torrent" },
                { "entry": 5, "name": "Copied .torrent file 6" },
            ],
            "leftOut": 0,
        })
    );

    let config = Config::load().expect("config");
    let mut answers = vec![opened.to_string()];
    for entry in 0..6 {
        match list(&open, token, entry, &worker) {
            Ok((preview, repeat, twin)) => {
                let offer = offer(preview, &config);
                let answer = EntryOffer {
                    offer,
                    repeat,
                    twin,
                };
                answers.push(serde_json::to_string(&answer).expect("json"));
            }
            Err(problem) => {
                assert_eq!(entry, 1, "{problem}");
                assert!(problem.starts_with("gone.torrent is not"), "{problem}");
                answers.push(problem);
            }
        }
    }
    let requests = open
        .add_several_requests(token, picks(&[0, 1]))
        .expect("requests");
    answers.push(serde_json::to_string(&add(requests, &worker)).expect("json"));

    let inside = folder.path().file_name().expect("name").to_string_lossy();
    for answer in answers {
        for hidden in [&*inside, "magnet:", "https:", "private", "secret"] {
            assert!(!answer.contains(hidden), "{hidden}: {answer}");
        }
    }
}

#[test]
fn an_entry_says_that_its_torrent_is_in_the_queue() {
    let job: Job = serde_json::from_value(serde_json::json!({
        "id": "7", "name": "film", "info_hash": "cd".repeat(20), "magnet": null, "requested": null,
        "state": "done", "detail": null, "files": [],
    }))
    .expect("job");
    let status = serde_json::json!({
        "job": job, "progress": null, "waiting": null, "peers": null,
    });
    let queue = |request: &Request| match request {
        Request::List => Ok(Response::Jobs(vec![
            serde_json::from_value(status.clone()).expect("status"),
        ])),
        other => worker(other),
    };
    let open = OpenPreview::default();
    let (token, _) = opened_review(&open, vec![magnet("ab"), magnet("cd")]);

    assert!(list(&open, token, 0, &queue).expect("list").1.is_none());
    let (preview, repeat, twin) = list(&open, token, 1, &queue).expect("list");
    let answer = EntryOffer {
        offer: offer(preview, &Config::load().expect("config")),
        repeat,
        twin,
    };
    let answer = serde_json::to_value(answer).expect("json");
    assert_eq!(answer["name"], "film");
    assert_eq!(answer["repeat"]["id"], "7");
    assert_eq!(answer["repeat"]["unfinished"], false);
    assert!(answer.get("twin").is_none());
}

#[test]
fn a_slow_link_holds_back_no_other() {
    let open = OpenPreview::default();
    let (token, _) = opened_review(&open, vec![magnet("ab"), magnet("cd")]);
    let (asked, is_asked) = mpsc::channel();
    let (answer, answered) = mpsc::channel::<()>();
    let patience = Duration::from_secs(20);

    std::thread::scope(|scope| {
        let slow = scope.spawn(|| {
            let answered = answered;
            let wait = |request: &Request| {
                if matches!(request, Request::Preview { .. }) {
                    asked.send(()).expect("listens");
                    answered.recv_timeout(patience).expect("goes on");
                }
                worker(request)
            };
            list(&open, token, 0, &wait).is_ok()
        });
        is_asked.recv_timeout(patience).expect("asked");
        assert!(list(&open, token, 1, &worker).is_ok());
        answer.send(()).expect("waits");
        assert!(slow.join().expect("no panic"));
    });
}

#[test]
fn an_old_token_lists_and_adds_nothing_and_a_late_answer_is_dropped() {
    let open = OpenPreview::default();
    let (old, _) = opened_review(&open, vec![magnet("ab")]);
    assert!(list(&open, old, 0, &worker).is_ok());

    let (token, _) = opened_review(&open, vec![magnet("ab"), magnet("cd")]);
    assert!(list(&open, old, 0, &worker).is_err());
    assert!(open.add_several_requests(old, picks(&[0])).is_err());
    assert!(list(&open, token, 2, &worker).is_err());

    // A single add starts while the list is on its way.
    let late = list(&open, token, 0, &|request| {
        if matches!(request, Request::Preview { .. }) {
            open.begin();
        }
        worker(request)
    });
    assert!(late.is_err());
    assert!(open.add_several_requests(token, picks(&[0])).is_err());
}

#[test]
fn a_review_and_a_single_file_list_do_not_answer_for_each_other() {
    let open = OpenPreview::default();
    let (token, _) = opened_review(&open, vec![magnet("ab")]);
    assert!(open.add_request(token, vec![0]).is_err());

    let token = open.begin();
    let single = Source::Magnet("magnet:?a".to_owned());
    open.keep(token, Held::Torrent(single, None));
    assert!(open.add_several_requests(token, picks(&[0])).is_err());
}

#[test]
fn the_later_of_two_twins_is_marked_whichever_list_comes_first() {
    let open = OpenPreview::default();
    let torrents = vec![copied('b'), magnet("cd"), copied('b'), magnet("cd")];
    let (token, _) = opened_review(&open, torrents);

    let twins = [3, 2, 1, 0].map(|entry| twin_of(&open, token, entry));
    assert_eq!(twins, [Some(1), Some(0), None, None]);
}

#[test]
fn a_linked_torrent_is_a_twin_once_it_is_here() {
    let open = OpenPreview::default();
    // The worker sends `a` for each link.
    let (token, _) = opened_review(&open, vec![linked("x"), copied('a'), linked("y")]);
    let twins = [0, 1, 2].map(|entry| twin_of(&open, token, entry));
    assert_eq!(twins, [Some(1), None, Some(1)]);

    let (token, _) = opened_review(&open, vec![linked("x"), linked("y")]);
    // Asked for again, it stays what it was.
    let twins = [1, 0, 1].map(|entry| twin_of(&open, token, entry));
    assert_eq!(twins, [None, Some(1), None]);
}

#[test]
fn adding_goes_in_order_and_past_a_failure() {
    let open = OpenPreview::default();
    let torrents = vec![magnet("ab"), magnet("cd"), magnet("ef"), magnet("12")];
    let (token, _) = opened_review(&open, torrents);
    for entry in [0, 1, 2] {
        list(&open, token, entry, &worker).expect("list");
    }
    let seen = RefCell::new(Vec::new());
    let ask = |request: &Request| {
        let Request::Add {
            source: Source::Magnet(link),
            files,
            origin: None,
        } = request
        else {
            return Err("not an add".to_owned());
        };
        assert_eq!(files, &Some(vec![0]));
        let mut seen = seen.borrow_mut();
        seen.push(link.contains(&"ab".repeat(20)));
        match seen.len() {
            2 => Err("the disk is full".to_owned()),
            count => Ok(Response::Added {
                id: format!("job {count}"),
            }),
        }
    };

    let requests = open
        .add_several_requests(token, picks(&[3, 2, 0, 1]))
        .expect("requests");
    let added = serde_json::to_value(add(requests, &ask)).expect("json");
    assert_eq!(
        added,
        serde_json::json!([
            { "entry": 0, "id": "job 1" },
            { "entry": 1, "problem": "The disk is full." },
            { "entry": 2, "id": "job 3" },
            { "entry": 3, "problem": "Its file list is not here." },
        ])
    );
    assert_eq!(*seen.borrow(), [true, false, false]);
    // The failed one can be tried again.
    assert!(open.add_several_requests(token, picks(&[1])).is_ok());
}

#[test]
fn a_file_is_added_with_where_it_came_from() {
    let folder = tempfile::tempdir().expect("folder");
    let path: PathBuf = folder.path().join("a.torrent");
    fs::write(&path, torrent('a')).expect("file");
    let open = OpenPreview::default();
    let (token, _) = opened_review(&open, vec![Target::Path(path.clone()), copied('b')]);
    list(&open, token, 0, &worker).expect("list");

    let requests = open
        .add_several_requests(token, picks(&[0]))
        .expect("requests");
    let expected = Request::Add {
        source: Source::Torrent(torrent('a')),
        files: Some(vec![0]),
        origin: Some(path),
    };
    assert_eq!(requests, [(0, Ok(expected))]);
}
