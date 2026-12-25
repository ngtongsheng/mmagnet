use std::fs;
use std::path::PathBuf;

use rsmagnet::gate::HeldReason;
use rsmagnet::worker::queue::{FileState, JobFile};

use super::delivered_folder;

fn file(state: FileState) -> JobFile {
    JobFile {
        index: 0,
        path: vec!["file".to_owned()],
        size: 1,
        state,
    }
}

/// Makes the file and the folders above it.
fn made(path: PathBuf) -> PathBuf {
    fs::create_dir_all(path.parent().expect("has a parent")).expect("folders");
    fs::write(&path, "x").expect("file");
    path
}

#[test]
fn it_is_the_torrent_s_folder_however_deep_the_first_file_lies() {
    let output = tempfile::tempdir().expect("temp");
    let path = made(output.path().join("Show").join("Season 1").join("a.mkv"));
    let files = [file(FileState::Clean { path })];

    let folder = delivered_folder(&files, output.path());

    assert_eq!(folder, Ok(output.path().join("Show")));
}

#[test]
fn a_file_right_in_the_output_folder_gives_that_folder_not_the_file() {
    let output = tempfile::tempdir().expect("temp");
    let path = made(output.path().join("a.iso"));
    let files = [file(FileState::Released { path })];

    let folder = delivered_folder(&files, output.path());

    assert_eq!(folder, Ok(output.path().to_path_buf()));
}

#[test]
fn a_file_elsewhere_gives_its_parent() {
    let output = tempfile::tempdir().expect("temp");
    let old = tempfile::tempdir().expect("temp");
    let path = made(old.path().join("Show").join("a.mkv"));
    let files = [file(FileState::Clean { path })];

    let folder = delivered_folder(&files, output.path());

    assert_eq!(folder, Ok(old.path().join("Show")));
}

#[test]
fn a_path_that_climbs_out_is_not_followed_to_the_top() {
    let root = tempfile::tempdir().expect("temp");
    let output = root.path().join("out");
    fs::create_dir(&output).expect("folder");
    made(root.path().join("a.iso"));
    let files = [file(FileState::Clean {
        path: output.join("..").join("a.iso"),
    })];

    let folder = delivered_folder(&files, &output);

    assert_eq!(folder, Ok(output.join("..")));
}

#[test]
fn held_and_pending_files_are_passed_over() {
    let output = tempfile::tempdir().expect("temp");
    let path = made(output.path().join("Film").join("film.mkv"));
    let files = [
        file(FileState::Pending),
        file(FileState::Held {
            reason: HeldReason::NotAllowlisted,
            detail: String::new(),
        }),
        file(FileState::Clean { path }),
    ];

    let folder = delivered_folder(&files, output.path());

    assert_eq!(folder, Ok(output.path().join("Film")));
    assert!(delivered_folder(&files[..2], output.path()).is_err());
}

#[test]
fn a_folder_that_is_gone_is_an_error() {
    let output = tempfile::tempdir().expect("temp");
    let files = [file(FileState::Clean {
        path: output.path().join("Gone").join("a.mkv"),
    })];

    assert!(delivered_folder(&files, output.path()).is_err());
}

#[test]
fn a_file_that_stands_where_the_folder_was_is_not_opened() {
    let output = tempfile::tempdir().expect("temp");
    made(output.path().join("Film"));
    let files = [file(FileState::Clean {
        path: output.path().join("Film").join("film.mkv"),
    })];

    assert!(delivered_folder(&files, output.path()).is_err());
}
