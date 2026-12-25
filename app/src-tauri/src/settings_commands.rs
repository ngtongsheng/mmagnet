//! What the Settings dialog asks for: the limits, downloads at once and keep-awake of `config.toml`, and whether links
//! and .torrent files open mmagnet. Done sends what was changed; a setting that stays as it is is not written.

use std::num::NonZeroU32;

use mmagnet::config::{Config, MIN_DOWNLOAD_LIMIT_KBPS, MIN_UPLOAD_LIMIT_KBPS};
use mmagnet::links;
use mmagnet::settings::{SettingsChange, WorkerUpdate};
use serde::{Deserialize, Serialize};

use crate::job_commands::{load, run};
use crate::vpn_commands::{Outcome, sentence};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    upload_limit_kbps: u32,
    min_upload_limit_kbps: u32,
    max_active: u64,
    /// `None` is no limit.
    download_limit_kbps: Option<u32>,
    min_download_limit_kbps: u32,
    keep_awake: bool,
    /// `None` if the registry cannot be read.
    links: Option<bool>,
    /// What the user may have to do about the links.
    notes: Vec<String>,
}

#[tauri::command]
pub async fn read_settings() -> Result<Settings, String> {
    run("Cannot read the settings", || {
        let config = load()?;
        let (links, notes) = match links::status() {
            Ok(status) => (
                Some(status.enabled),
                status.notes.iter().map(|note| sentence(note)).collect(),
            ),
            Err(e) => (None, vec![sentence(&format!("cannot read the links: {e}"))]),
        };
        Ok(Settings {
            upload_limit_kbps: config.upload_limit_kbps.get(),
            min_upload_limit_kbps: MIN_UPLOAD_LIMIT_KBPS,
            max_active: config.max_active.get() as u64,
            download_limit_kbps: config.download_limit_kbps.map(NonZeroU32::get),
            min_download_limit_kbps: MIN_DOWNLOAD_LIMIT_KBPS,
            keep_awake: config.keep_awake,
            links,
            notes,
        })
    })
    .await
}

/// A new download limit; no number ends the limit. A bare optional number could not tell that from "unchanged".
#[derive(Debug, Deserialize)]
pub struct DownloadLimit {
    kbps: Option<u32>,
}

/// Saves the values that are given. The answer has a sentence for each thing that did not go as asked, or that the
/// user may have to do.
#[tauri::command]
pub async fn save_settings(
    upload_limit_kbps: Option<u32>,
    max_active: Option<u32>,
    download_limit: Option<DownloadLimit>,
    keep_awake: Option<bool>,
    links: Option<bool>,
) -> Result<Vec<String>, String> {
    run("Cannot save", move || {
        let mut sentences = Vec::new();
        let asked = SettingsChange {
            upload_limit_kbps,
            max_active,
            download_limit_kbps: download_limit.map(|limit| limit.kbps),
            keep_awake,
        };
        if let Some(change) = changed(&load()?, asked) {
            let saved = change.save().map_err(|e| e.to_string())?;
            let outcome = limits_outcome(&saved.worker);
            if outcome.stays {
                sentences.push(outcome.sentence);
            }
        }
        if let Some(on) = links {
            // The numbers are saved by now, so a failure is one more thing to tell.
            match if on {
                links::enable()
            } else {
                links::disable()
            } {
                Ok(status) => sentences.extend(status.notes.iter().map(|note| sentence(note))),
                Err(e) => sentences.push(sentence(&format!("cannot change the links: {e}"))),
            }
        }
        Ok(sentences)
    })
    .await
}

/// What of the asked values differs from what `config.toml` holds now.
fn changed(config: &Config, asked: SettingsChange) -> Option<SettingsChange> {
    let upload = config.upload_limit_kbps.get();
    let download = config.download_limit_kbps.map(NonZeroU32::get);
    let change = SettingsChange {
        upload_limit_kbps: asked.upload_limit_kbps.filter(|&new| new != upload),
        max_active: asked
            .max_active
            .filter(|&new| u64::from(new) != config.max_active.get() as u64),
        download_limit_kbps: asked.download_limit_kbps.filter(|&new| new != download),
        keep_awake: asked.keep_awake.filter(|&new| new != config.keep_awake),
    };
    (change != SettingsChange::default()).then_some(change)
}

fn limits_outcome(update: &WorkerUpdate) -> Outcome {
    match update {
        WorkerUpdate::Active => Outcome {
            stays: false,
            sentence: "Saved. The worker uses it now.".to_owned(),
        },
        WorkerUpdate::NoWorker => Outcome {
            stays: false,
            sentence: "Saved. The next background worker uses it.".to_owned(),
        },
        WorkerUpdate::NotTaken(problem) => Outcome {
            stays: true,
            sentence: sentence(&format!("saved, but the worker did not take it: {problem}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::path::PathBuf;

    use mmagnet::safety::allowlist::Allowlist;

    use super::*;

    #[test]
    fn an_unchanged_setting_is_not_written() {
        let config = Config {
            quarantine_dir: PathBuf::new(),
            output_dir: PathBuf::new(),
            state_dir: PathBuf::new(),
            allowlist: Allowlist::default(),
            upload_limit_kbps: NonZeroU32::new(50).expect("nonzero"),
            download_limit_kbps: None,
            max_active: NonZeroUsize::new(3).expect("nonzero"),
            keep_awake: true,
            vpn_adapter: None,
        };
        let asked = |upload_limit_kbps, max_active| SettingsChange {
            upload_limit_kbps,
            max_active,
            ..SettingsChange::default()
        };
        let options = |download_limit_kbps, keep_awake| SettingsChange {
            download_limit_kbps,
            keep_awake,
            ..SettingsChange::default()
        };

        assert_eq!(changed(&config, asked(Some(50), Some(3))), None);
        assert_eq!(changed(&config, asked(None, None)), None);
        assert_eq!(changed(&config, options(Some(None), Some(true))), None);
        assert_eq!(
            changed(&config, asked(Some(60), Some(3))),
            Some(asked(Some(60), None))
        );
        assert_eq!(
            changed(&config, asked(Some(50), Some(4))),
            Some(asked(None, Some(4)))
        );
        assert_eq!(
            changed(&config, options(Some(Some(100)), Some(false))),
            Some(options(Some(Some(100)), Some(false)))
        );
    }

    #[test]
    fn every_update_of_the_limits_has_a_sentence() {
        for (update, stays) in [
            (WorkerUpdate::Active, false),
            (WorkerUpdate::NoWorker, false),
            (WorkerUpdate::NotTaken("it is older".to_owned()), true),
        ] {
            let outcome = limits_outcome(&update);
            assert_eq!(outcome.stays, stays, "{update:?}");
            assert!(
                outcome.sentence.starts_with("Saved"),
                "{}",
                outcome.sentence
            );
        }
    }
}
