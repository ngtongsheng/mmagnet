//! The files of a torrent as folders: what is ticked and what is folded away. No terminal code.

use std::collections::HashMap;

use mmagnet::junk::{self, Reason};
use mmagnet::worker::ipc::PreviewFile;

/// The box in front of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    On,
    /// A folder with some of its files ticked.
    Partly,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder {
        folded: bool,
    },
    /// `held`: not on the allowlist, so it stays in quarantine.
    File {
        held: bool,
        junk: Option<Reason>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub name: &'a str,
    /// How many folders it is in.
    pub depth: usize,
    /// Of the file, or of all files in the folder.
    pub size: u64,
    pub tick: Tick,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    pub picked: usize,
    pub files: usize,
    /// Of the picked files.
    pub bytes: u64,
    /// Picked files that are not on the allowlist.
    pub held: usize,
}

#[derive(Debug)]
struct Node {
    name: String,
    depth: usize,
    size: u64,
    /// One past the last node inside this one.
    end: usize,
    entry: Entry,
}

#[derive(Debug)]
enum Entry {
    Folder {
        folded: bool,
    },
    File {
        /// The position in the torrent.
        index: usize,
        allowlisted: bool,
        junk: Option<Reason>,
        picked: bool,
    },
}

/// A folder or file while the tree is built.
struct Draft<'a> {
    name: &'a str,
    file: Option<(&'a PreviewFile, Option<Reason>)>,
    children: Vec<usize>,
}

/// Rows are counted as they are listed, without what folded folders hide.
#[derive(Debug)]
pub struct FileTree {
    /// Each folder is followed by what is in it.
    nodes: Vec<Node>,
    /// The nodes that no folded folder hides.
    visible: Vec<usize>,
}

impl FileTree {
    /// Folders are listed where their first file is in the torrent. `picked` says which files are
    /// ticked at the start, and is told why one is likely junk.
    pub fn new(
        files: &[PreviewFile],
        picked: impl Fn(&PreviewFile, Option<Reason>) -> bool,
    ) -> Self {
        let nodes = listed(&drafts(files), picked);
        let mut tree = Self {
            nodes,
            visible: Vec::new(),
        };
        tree.measure();
        tree.show();
        tree
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn row(&self, row: usize) -> Option<Row<'_>> {
        let at = *self.visible.get(row)?;
        let node = &self.nodes[at];
        let (kind, tick) = match node.entry {
            Entry::Folder { folded } => (Kind::Folder { folded }, self.tick(at)),
            Entry::File {
                allowlisted,
                junk,
                picked,
                ..
            } => {
                let tick = if picked { Tick::On } else { Tick::Off };
                let held = !allowlisted;
                (Kind::File { held, junk }, tick)
            }
        };
        Some(Row {
            name: &node.name,
            depth: node.depth,
            size: node.size,
            tick,
            kind,
        })
    }

    /// The path of a row, folders included.
    pub fn path(&self, row: usize) -> String {
        let Some(&at) = self.visible.get(row) else {
            return String::new();
        };
        let mut depth = self.nodes[at].depth;
        let mut names = vec![self.nodes[at].name.as_str()];
        for node in self.nodes[..at].iter().rev() {
            if node.depth < depth {
                depth = node.depth;
                names.push(&node.name);
            }
        }
        names.reverse();
        names.join("/")
    }

    /// Ticks a file or all files of a folder. A folder that is fully ticked is cleared.
    pub fn toggle(&mut self, row: usize) {
        if let Some(&at) = self.visible.get(row) {
            let on = self.tick(at) != Tick::On;
            self.set(at, self.nodes[at].end, on);
        }
    }

    pub fn pick_all(&mut self, on: bool) {
        self.set(0, self.nodes.len(), on);
    }

    /// Does nothing on a file.
    pub fn set_folded(&mut self, row: usize, fold: bool) {
        if let Some(&at) = self.visible.get(row)
            && let Entry::Folder { folded } = &mut self.nodes[at].entry
        {
            *folded = fold;
            self.show();
        }
    }

    pub fn flip_fold(&mut self, row: usize) {
        if let Some(Kind::Folder { folded }) = self.row(row).map(|row| row.kind) {
            self.set_folded(row, !folded);
        }
    }

    /// Positions in the torrent of the ticked files, in ascending order.
    pub fn picked(&self) -> Vec<usize> {
        let mut picked: Vec<usize> = self
            .nodes
            .iter()
            .filter_map(|node| match node.entry {
                Entry::File {
                    index,
                    picked: true,
                    ..
                } => Some(index),
                _ => None,
            })
            .collect();
        picked.sort_unstable();
        picked
    }

    pub fn summary(&self) -> Summary {
        let mut summary = Summary {
            picked: 0,
            files: 0,
            bytes: 0,
            held: 0,
        };
        for node in &self.nodes {
            let Entry::File {
                allowlisted,
                picked,
                ..
            } = node.entry
            else {
                continue;
            };
            summary.files += 1;
            if picked {
                summary.picked += 1;
                summary.bytes = summary.bytes.saturating_add(node.size);
                summary.held += usize::from(!allowlisted);
            }
        }
        summary
    }

    fn tick(&self, at: usize) -> Tick {
        let (mut on, mut off) = (false, false);
        for node in &self.nodes[at..self.nodes[at].end] {
            if let Entry::File { picked, .. } = node.entry {
                on |= picked;
                off |= !picked;
            }
        }
        match (on, off) {
            (true, true) => Tick::Partly,
            (true, false) => Tick::On,
            _ => Tick::Off,
        }
    }

    fn set(&mut self, from: usize, to: usize, on: bool) {
        for node in &mut self.nodes[from..to] {
            if let Entry::File { picked, .. } = &mut node.entry {
                *picked = on;
            }
        }
    }

    /// Finds where each folder ends and sums its size.
    fn measure(&mut self) {
        for at in (0..self.nodes.len()).rev() {
            let depth = self.nodes[at].depth;
            let mut end = at + 1;
            let mut size = self.nodes[at].size;
            while let Some(child) = self.nodes.get(end).filter(|child| child.depth > depth) {
                size = size.saturating_add(child.size);
                end = child.end;
            }
            self.nodes[at].end = end;
            self.nodes[at].size = size;
        }
    }

    fn show(&mut self) {
        self.visible.clear();
        let mut at = 0;
        while let Some(node) = self.nodes.get(at) {
            self.visible.push(at);
            at = match node.entry {
                Entry::Folder { folded: true } => node.end,
                _ => at + 1,
            };
        }
    }
}

/// The folders and files under a root, which is the first.
fn drafts(files: &[PreviewFile]) -> Vec<Draft<'_>> {
    let draft = |name, file| Draft {
        name,
        file,
        children: Vec::new(),
    };
    let mut drafts = vec![draft("", None)];
    let mut folders: HashMap<(usize, &str), usize> = HashMap::new();
    for (file, junk) in files.iter().zip(junk::reasons(files)) {
        let Some((name, path)) = file.path.split_last() else {
            continue;
        };
        let mut parent = 0;
        for folder in path {
            parent = *folders.entry((parent, folder)).or_insert_with(|| {
                let new = drafts.len();
                drafts.push(draft(folder, None));
                drafts[parent].children.push(new);
                new
            });
        }
        let new = drafts.len();
        drafts.push(draft(name, Some((file, junk))));
        drafts[parent].children.push(new);
    }
    drafts
}

/// Puts each folder before what is in it. No recursion: a torrent can nest folders very deeply.
fn listed(
    drafts: &[Draft<'_>],
    picked: impl Fn(&PreviewFile, Option<Reason>) -> bool,
) -> Vec<Node> {
    let below = |at: usize, depth| {
        let children = drafts[at].children.iter().rev();
        children.map(move |&child| (child, depth))
    };
    let mut nodes = Vec::with_capacity(drafts.len());
    let mut waiting: Vec<(usize, usize)> = below(0, 0).collect();
    while let Some((at, depth)) = waiting.pop() {
        let draft = &drafts[at];
        let entry = draft
            .file
            .map_or(Entry::Folder { folded: false }, |(file, junk)| {
                Entry::File {
                    index: file.index,
                    allowlisted: file.allowlisted,
                    junk,
                    picked: picked(file, junk),
                }
            });
        nodes.push(Node {
            name: draft.name.to_owned(),
            depth,
            size: draft.file.map_or(0, |(file, _)| file.size),
            end: 0,
            entry,
        });
        waiting.extend(below(at, depth + 1));
    }
    nodes
}

#[cfg(test)]
mod tests;
