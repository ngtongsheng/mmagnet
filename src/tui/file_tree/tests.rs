use super::*;

fn file(index: usize, path: &str, size: u64, allowlisted: bool) -> PreviewFile {
    PreviewFile {
        index,
        path: path.split('/').map(str::to_owned).collect(),
        size,
        allowlisted,
    }
}

/// Positions 1 and 4 are padding, and the files of a folder are not next to each other.
fn show() -> FileTree {
    let files = [
        file(0, "Show/S1/e1.mkv", 10, true),
        file(2, "readme.txt", 1, false),
        file(3, "Show/S2/e1.mkv", 20, true),
        file(5, "Show/S1/e2.mkv", 30, true),
    ];
    FileTree::new(&files, |file, _| file.allowlisted)
}

fn rows(tree: &FileTree) -> Vec<(usize, &str, u64, Tick)> {
    (0..tree.len())
        .filter_map(|row| tree.row(row))
        .map(|row| (row.depth, row.name, row.size, row.tick))
        .collect()
}

#[test]
fn nested_folders_hold_their_files_and_sizes() {
    let tree = show();
    assert_eq!(
        rows(&tree),
        [
            (0, "Show", 60, Tick::On),
            (1, "S1", 40, Tick::On),
            (2, "e1.mkv", 10, Tick::On),
            (2, "e2.mkv", 30, Tick::On),
            (1, "S2", 20, Tick::On),
            (2, "e1.mkv", 20, Tick::On),
            (0, "readme.txt", 1, Tick::Off),
        ]
    );
    assert_eq!(tree.path(3), "Show/S1/e2.mkv");
    assert_eq!(tree.path(4), "Show/S2");
    assert_eq!(tree.picked(), [0, 3, 5]);
}

#[test]
fn a_folder_is_partly_ticked_and_ticking_it_completes_it_first() {
    let mut tree = show();
    tree.toggle(2);
    let ticks = |tree: &FileTree| [0, 1, 4].map(|row| tree.row(row).map(|row| row.tick));
    assert_eq!(
        ticks(&tree),
        [Some(Tick::Partly), Some(Tick::Partly), Some(Tick::On)]
    );
    tree.toggle(0);
    assert_eq!(tree.picked(), [0, 3, 5]);
    tree.toggle(0);
    assert_eq!(tree.picked(), [0_usize; 0]);
    assert_eq!(ticks(&tree), [Some(Tick::Off); 3]);
}

#[test]
fn folding_hides_rows_and_keeps_ticks() {
    let mut tree = show();
    tree.toggle(3);
    tree.set_folded(1, true);
    assert_eq!(tree.len(), 5);
    assert_eq!(tree.row(1).map(|row| row.tick), Some(Tick::Partly));
    assert_eq!(tree.row(2).map(|row| row.name), Some("S2"));
    tree.flip_fold(0);
    assert_eq!(tree.len(), 2);
    assert_eq!(tree.picked(), [0, 3]);
    // Folding a file does nothing.
    tree.set_folded(1, true);
    tree.flip_fold(0);
    assert_eq!(tree.len(), 5, "the inner folder stays folded");
    tree.set_folded(1, false);
    assert_eq!(tree.len(), 7);
    assert_eq!(tree.picked(), [0, 3]);
}

#[test]
fn all_and_none_reach_hidden_files_and_count_what_will_be_held() {
    let mut tree = show();
    tree.set_folded(0, true);
    tree.pick_all(true);
    assert_eq!(tree.picked(), [0, 2, 3, 5]);
    let all = Summary {
        picked: 4,
        files: 4,
        bytes: 61,
        held: 1,
    };
    assert_eq!(tree.summary(), all);
    tree.pick_all(false);
    let none = Summary {
        picked: 0,
        files: 4,
        bytes: 0,
        held: 0,
    };
    assert_eq!(tree.summary(), none);
}

#[test]
fn very_deep_folders_do_not_overflow() {
    let path = "d/".repeat(100_000) + "a.mkv";
    let tree = FileTree::new(&[file(0, &path, 7, true)], |_, _| true);
    assert_eq!(tree.len(), 100_001);
    assert_eq!(tree.row(0).map(|row| row.size), Some(7));
}
