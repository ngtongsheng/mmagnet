//! The file list that a choice is made from, and the change of a job's choice.

use mmagnet::config::Config;
use mmagnet::disk::free_space;
use mmagnet::junk;
use mmagnet::text::printable;
use mmagnet::worker::ipc::{Preview, Request, Response};
use serde::Serialize;

use crate::job_commands::{load, run, send};
use crate::queue_snapshot::UNEXPECTED;

/// A torrent's files, as the page gets them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    name: String,
    files: Vec<OfferedFile>,
    /// Room where downloads go. `None` if the disk does not say.
    free_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
struct OfferedFile {
    index: usize,
    /// With its folders inside the torrent.
    name: String,
    size: u64,
    allowlisted: bool,
    /// Why it is likely junk, if it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    junk: Option<junk::Reason>,
}

pub fn offer(preview: Preview, config: &Config) -> Offer {
    let junk = junk::reasons(&preview.files);
    Offer {
        name: printable(&preview.name),
        files: preview
            .files
            .into_iter()
            .zip(junk)
            .map(|(file, junk)| OfferedFile {
                index: file.index,
                name: printable(&file.path.join("/")),
                size: file.size,
                allowlisted: file.allowlisted,
                junk,
            })
            .collect(),
        free_bytes: free_space(&config.quarantine_dir).ok(),
    }
}

#[derive(Debug, Serialize)]
pub struct JobChoice {
    #[serde(flatten)]
    offer: Offer,
    /// The `index` of each picked file.
    picked: Vec<usize>,
}

#[tauri::command]
pub async fn job_files(id: String) -> Result<JobChoice, String> {
    run("Cannot list the files", move || {
        let config = load()?;
        let Response::Files { preview, picked } = send(&config, &Request::Files { id })? else {
            return Err(UNEXPECTED.to_owned());
        };
        Ok(JobChoice {
            offer: offer(preview, &config),
            picked,
        })
    })
    .await
}

#[tauri::command]
pub async fn select_files(id: String, files: Vec<usize>) -> Result<(), String> {
    run("Cannot change the files", move || {
        send(&load()?, &Request::Select { id, files }).map(drop)
    })
    .await
}
