//! A web download in the Add dialog. The link and the name and size that the site gave stay here: the page sends back
//! the token and the SHA-256 that the user typed.

use mmagnet::config::Config;
use mmagnet::pasted;
use mmagnet::text::printable;
use mmagnet::worker::ipc::{Request, Response, WebPreview};
use serde::Serialize;
use tauri::State;

use super::{Held, OpenPreview};
use crate::clicked::Target;
use crate::job_commands::{load, run, send};
use crate::queue_snapshot::UNEXPECTED;

const NOT_A_HASH: &str = "that is not a SHA-256, which has 64 characters of 0 to 9 and a to f; leave it empty if the site gives none";

/// What the dialog is about.
#[derive(Debug)]
pub(super) struct Download {
    url: String,
    name: String,
    size: u64,
}

/// What the page gets of it.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename = "web")]
pub(super) struct Offered {
    name: String,
    size: u64,
    allowlisted: bool,
}

/// The link of a target that is a file to download. A link to a .torrent file is not one.
pub(super) fn link(target: &Target) -> Option<String> {
    let Target::Path(path) = target else {
        return None;
    };
    path.to_str()
        .filter(|text| pasted::web_link(text))
        .map(str::to_owned)
}

pub(super) fn preview(config: &Config, url: String) -> Result<(Download, Offered), String> {
    let request = Request::PreviewWeb { url: url.clone() };
    let Response::WebPreview(found) = send(config, &request)? else {
        return Err(UNEXPECTED.to_owned());
    };
    Ok(taken(url, found))
}

/// The worker gets the name back as it gave it; the page gets it as plain text.
pub(super) fn taken(url: String, found: WebPreview) -> (Download, Offered) {
    let offered = Offered {
        name: printable(&found.name),
        size: found.size,
        allowlisted: found.allowlisted,
    };
    let download = Download {
        url,
        name: found.name,
        size: found.size,
    };
    (download, offered)
}

impl OpenPreview {
    pub(super) fn add_web_request(&self, token: u64, typed: &str) -> Result<Request, String> {
        let kept = self.kept();
        let Some(Held::Web(download)) = kept.of(token) else {
            return Err("this dialog is out of date, paste the link again".to_owned());
        };
        let sha256 = match typed.trim() {
            "" => None,
            typed => Some(pasted::sha256(typed).ok_or(NOT_A_HASH)?),
        };
        Ok(Request::AddWeb {
            url: download.url.clone(),
            name: download.name.clone(),
            size: download.size,
            sha256,
        })
    }
}

/// Adds the web download of the open dialog; the answer is the new job's id.
#[tauri::command]
pub async fn add_web(
    open: State<'_, OpenPreview>,
    token: u64,
    sha256: String,
) -> Result<String, String> {
    let request = open.add_web_request(token, &sha256);
    run("Cannot add", move || {
        let Response::Added { id } = send(&load()?, &request?)? else {
            return Err(UNEXPECTED.to_owned());
        };
        Ok(id)
    })
    .await
}
