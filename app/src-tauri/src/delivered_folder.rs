//! Which folder "Open folder" shows for a job: where its files arrived. The path comes from the queue, never from the page.

use std::path::{Component, Path, PathBuf};

use rsmagnet::worker::queue::{FileState, JobFile};

/// The folder directly below `output_dir` that holds the first delivered file, else that file's parent.
/// The error is a sentence for the user. The answer is always a folder, so opening it runs nothing.
pub fn delivered_folder(files: &[JobFile], output_dir: &Path) -> Result<PathBuf, String> {
    let file = files
        .iter()
        .find_map(|file| match &file.state {
            FileState::Clean { path } | FileState::Released { path } => Some(path),
            FileState::Pending | FileState::Held { .. } => None,
        })
        .ok_or("no file of this job is in Downloads")?;
    let folder = top_folder(file, output_dir)
        .or_else(|| file.parent().map(Path::to_path_buf))
        .filter(|folder| folder.is_dir())
        .ok_or("the folder is not there any more")?;
    Ok(folder)
}

fn top_folder(file: &Path, output_dir: &Path) -> Option<PathBuf> {
    let mut below = file.strip_prefix(output_dir).ok()?.components();
    // Only a plain name: `..` would leave `output_dir`.
    match (below.next()?, below.next()) {
        (Component::Normal(name), Some(_)) => Some(output_dir.join(name)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
