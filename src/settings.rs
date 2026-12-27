//! Changes the settings that mmagnet itself may change in `config.toml`, and nothing else in it,
//! and tells a running worker about them.

use std::fs;
use std::io;
use std::path::Path;

use librqbit_dualstack_sockets::Adapter;
use toml_edit::{DocumentMut, Item, RawString, Value};

use crate::adapter_kind::{AdapterKind, adapter_kind};
use crate::config::{Config, ConfigError, Location, read_text};
use crate::worker::ipc::{Client, FailureKind, NetworkStatus, Request, Response};
use crate::worker::queue::write_atomically;
use crate::worker::{VpnSources, unusable_adapter};

/// New values for `config.toml`; `None` leaves a setting as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub upload_limit_kbps: Option<u32>,
    pub max_active: Option<u32>,
    /// `Some(None)` ends the limit: the key leaves the file.
    pub download_limit_kbps: Option<Option<u32>>,
    pub keep_awake: Option<bool>,
}

/// A change that is in `config.toml` now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The settings that the file holds.
    pub config: Config,
    pub worker: WorkerUpdate,
}

/// What became of the saved values in the background worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerUpdate {
    /// The running worker uses them.
    Active,
    /// No worker runs. The next one reads the file.
    NoWorker,
    /// The running worker did not take them, for this reason.
    NotTaken(String),
}

/// A VPN lock, or its end, that is in `config.toml` now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedLock {
    /// The settings that the file holds.
    pub config: Config,
    pub worker: LockUpdate,
}

/// What became of the saved `vpn_adapter` in the background worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockUpdate {
    /// The running worker follows it; this is its network now.
    Active(NetworkStatus),
    /// No worker runs. The next one reads the file.
    NoWorker,
    /// The running worker was started by a version without the lock: it uses the normal connection.
    OlderWorker,
    /// The running worker did not take it, for this reason.
    NotTaken(String),
}

/// A network adapter that `vpn_adapter` can name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterChoice {
    pub name: String,
    pub kind: AdapterKind,
    pub connected: bool,
    /// Why a lock to it would hold all downloads now.
    pub problem: Option<String>,
}

/// The adapters of this PC without loopback, usable ones first.
pub fn adapter_choices() -> anyhow::Result<Vec<AdapterChoice>> {
    (VpnSources::this_pc().adapters)().map(choices)
}

fn choices(adapters: Vec<Adapter>) -> Vec<AdapterChoice> {
    let mut choices: Vec<_> = adapters
        .into_iter()
        .filter(|adapter| !adapter.loopback)
        .map(|adapter| AdapterChoice {
            problem: unusable_adapter(&adapter),
            connected: adapter.connected,
            kind: adapter_kind(adapter.if_type, &adapter.description, &adapter.name),
            name: adapter.name,
        })
        .collect();
    choices.sort_by_key(|choice| choice.problem.is_some());
    choices
}

/// Writes `vpn_adapter`, or removes it with `None`, then tells a running worker. An error means
/// that nothing was saved. Blocks until the worker has let go of its old network.
pub fn save_vpn_lock(adapter: Option<&str>) -> Result<SavedLock, ConfigError> {
    let location = Location::find()?;
    let config = lock_to(&location.file, location.home.as_deref(), adapter)?;
    let worker = tell_worker_lock(&config);
    Ok(SavedLock { config, worker })
}

fn lock_to(path: &Path, home: Option<&Path>, adapter: Option<&str>) -> Result<Config, ConfigError> {
    rewrite(path, home, |document| match adapter {
        Some(name) => set(document, "vpn_adapter", name.into()),
        None => remove(document, "vpn_adapter"),
    })
}

/// Connects to the worker if one runs. Never starts one.
pub fn running_worker(config: &Config) -> io::Result<Option<Client>> {
    match Client::connect(config) {
        Ok(client) => Ok(Some(client)),
        // The same two errors make `Client::connect_or_start` start a worker.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

impl SettingsChange {
    /// Writes the change into the file that [`Config::load`] reads, then tells a running worker.
    /// An error means that nothing was saved: a file that is invalid, or would become so, is not
    /// touched. Blocks while it talks to the worker.
    pub fn save(&self) -> Result<Saved, ConfigError> {
        let location = Location::find()?;
        let before = Config::load()?;
        let config = self.save_to(&location.file, location.home.as_deref())?;
        let download_options_changed = (before.download_limit_kbps, before.keep_awake)
            != (config.download_limit_kbps, config.keep_awake);
        let worker = tell_worker(&config, download_options_changed);
        Ok(Saved { config, worker })
    }

    fn save_to(&self, path: &Path, home: Option<&Path>) -> Result<Config, ConfigError> {
        rewrite(path, home, |document| {
            for (key, new) in [
                ("upload_limit_kbps", self.upload_limit_kbps),
                ("max_active", self.max_active),
            ] {
                if let Some(new) = new {
                    set(document, key, i64::from(new).into());
                }
            }
            match self.download_limit_kbps {
                Some(Some(new)) => set(document, "download_limit_kbps", i64::from(new).into()),
                Some(None) => remove(document, "download_limit_kbps"),
                None => {}
            }
            if let Some(new) = self.keep_awake {
                set(document, "keep_awake", new.into());
            }
        })
    }
}

/// Changes a valid file into a valid file, or leaves it as it is.
fn rewrite(
    path: &Path,
    home: Option<&Path>,
    edit: impl FnOnce(&mut DocumentMut),
) -> Result<Config, ConfigError> {
    let text = read_text(path)?;
    let before = Config::parse(&text, path, home)?;
    let mut document: DocumentMut = text
        .parse()
        .map_err(|e| ConfigError::Write(path.to_owned(), io::Error::other(e)))?;
    edit(&mut document);
    let changed = as_written_before(&text, document.to_string());
    if changed == text {
        return Ok(before);
    }
    let config = Config::parse(&changed, path, home)?;
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| write_atomically(path, changed.as_bytes()))
        .map_err(|e| ConfigError::Write(path.to_owned(), e))?;
    Ok(config)
}

/// Sends the limits to the worker if one runs, and the download options if one of them changed.
/// Never starts a worker.
pub(crate) fn tell_worker(config: &Config, download_options_changed: bool) -> WorkerUpdate {
    let mut client = match running_worker(config) {
        Ok(Some(client)) => client,
        Ok(None) => return WorkerUpdate::NoWorker,
        Err(e) => return WorkerUpdate::NotTaken(e.to_string()),
    };
    let limits = Request::SetLimits {
        upload_limit_kbps: config.upload_limit_kbps,
        max_active: config.max_active,
    };
    let options = Request::SetDownloadOptions {
        download_limit_kbps: config.download_limit_kbps,
        keep_awake: config.keep_awake,
    };
    let requests = [
        Some((limits, Response::LimitsSet)),
        download_options_changed.then_some((options, Response::DownloadOptionsSet)),
    ];
    for (request, done) in requests.into_iter().flatten() {
        let problem = match client.request(&request) {
            Ok(Ok(response)) if response == done => continue,
            Ok(Ok(_)) => "the worker gave an unexpected answer".to_owned(),
            // The values are valid, so only a worker that does not know the request calls it that.
            Ok(Err(failure)) if failure.kind == FailureKind::Invalid => {
                "the running worker is an older version; it uses the new values after it restarts"
                    .to_owned()
            }
            Ok(Err(failure)) => failure.message,
            Err(e) => e.to_string(),
        };
        return WorkerUpdate::NotTaken(problem);
    }
    WorkerUpdate::Active
}

fn tell_worker_lock(config: &Config) -> LockUpdate {
    let mut client = match running_worker(config) {
        Ok(Some(client)) => client,
        Ok(None) => return LockUpdate::NoWorker,
        Err(e) => return LockUpdate::NotTaken(e.to_string()),
    };
    let request = Request::SetVpnLock {
        adapter: config.vpn_adapter.clone(),
    };
    let problem = match client.request(&request) {
        Ok(Ok(Response::Network(status))) => return LockUpdate::Active(status),
        Ok(Ok(_)) => "the worker gave an unexpected answer".to_owned(),
        // The name is valid, so only a worker that does not know the request calls it that.
        Ok(Err(failure)) if failure.kind == FailureKind::Invalid => return LockUpdate::OlderWorker,
        Ok(Err(failure)) => failure.message,
        Err(e) => e.to_string(),
    };
    LockUpdate::NotTaken(problem)
}

/// toml_edit drops a byte order mark and ends lines with a bare `\n`. Windows editors write both.
fn as_written_before(before: &str, mut changed: String) -> String {
    if before.contains("\r\n") {
        changed = changed.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    if before.starts_with('\u{feff}') {
        changed.insert(0, '\u{feff}');
    }
    changed
}

fn set(document: &mut DocumentMut, key: &str, mut new: Value) {
    if let Some(old) = document.get_mut(key).and_then(Item::as_value_mut) {
        // The decor holds the comment behind the value.
        *new.decor_mut() = old.decor().clone();
        *old = new;
        return;
    }
    // Comments after the last key belong to the file, not below the key added now.
    let mut above = document.trailing().as_str().unwrap_or_default().to_owned();
    if !above.is_empty() && !above.ends_with('\n') {
        above.push('\n');
    }
    document.set_trailing("");
    document.insert(key, Item::Value(new));
    if let Some(mut added) = document.key_mut(key) {
        added.leaf_decor_mut().set_prefix(above);
    }
}

/// The text of a comment or blank area that toml_edit keeps around a key or value.
fn text(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
}

/// Removes the line of `key` and keeps the comments above and behind it.
fn remove(document: &mut DocumentMut, key: &str) {
    let next = document
        .iter()
        .map(|(name, _)| name)
        .skip_while(|name| *name != key)
        .nth(1)
        .map(str::to_owned);
    let Some((removed, item)) = document.remove_entry(key) else {
        return;
    };
    let mut kept = text(removed.leaf_decor().prefix()).to_owned();
    let behind = text(item.as_value().and_then(|value| value.decor().suffix())).trim();
    if !behind.is_empty() {
        kept.push_str(behind);
        kept.push('\n');
    }
    match next.and_then(|next| document.key_mut(&next)) {
        Some(mut next) => {
            kept.push_str(text(next.leaf_decor().prefix()));
            next.leaf_decor_mut().set_prefix(kept);
        }
        None => {
            kept.push_str(document.trailing().as_str().unwrap_or_default());
            document.set_trailing(kept);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(limit: u32) -> SettingsChange {
        SettingsChange {
            upload_limit_kbps: Some(limit),
            ..SettingsChange::default()
        }
    }

    fn active(jobs: u32) -> SettingsChange {
        SettingsChange {
            max_active: Some(jobs),
            ..SettingsChange::default()
        }
    }

    /// The file's content after `change` was saved over `before`.
    fn saved(before: &str, change: SettingsChange) -> String {
        let home = tempfile::tempdir().expect("temp dir");
        let path = home.path().join("config.toml");
        fs::write(&path, before).expect("write config");
        change.save_to(&path, Some(home.path())).expect("save");
        fs::read_to_string(&path).expect("read config")
    }

    #[test]
    fn a_missing_file_and_folder_are_created_with_only_the_changed_key() {
        let home = tempfile::tempdir().expect("temp dir");
        let folder = home.path().join("new").join("mmagnet");
        let path = folder.join("config.toml");
        let config = upload(250).save_to(&path, Some(home.path())).expect("save");
        assert_eq!(config.upload_limit_kbps.get(), 250);
        assert_eq!(
            fs::read_to_string(&path).expect("read config"),
            "upload_limit_kbps = 250\n"
        );
        assert_eq!(fs::read_dir(folder).expect("list").count(), 1);
    }

    #[test]
    fn comments_key_order_and_other_keys_survive() {
        let before = "# mine\n\nmax_active   =  3 # three at once\nallowlist = [\n  'mkv', # video\n]\n\
                      # capped\nupload_limit_kbps = 50\t# slow line\n# end\n";
        let change = SettingsChange {
            upload_limit_kbps: Some(200),
            max_active: Some(5),
            ..SettingsChange::default()
        };
        let after = before.replace("=  3", "=  5").replace("= 50", "= 200");
        assert_eq!(saved(before, change), after);
    }

    #[test]
    fn a_new_key_goes_below_the_comments_at_the_end() {
        assert_eq!(
            saved("max_active = 3\n# upload_limit_kbps = 100", upload(40)),
            "max_active = 3\n# upload_limit_kbps = 100\nupload_limit_kbps = 40\n"
        );
        assert_eq!(
            saved("# only a note\n", active(4)),
            "# only a note\nmax_active = 4\n"
        );
    }

    fn download(limit: Option<u32>) -> SettingsChange {
        SettingsChange {
            download_limit_kbps: Some(limit),
            ..SettingsChange::default()
        }
    }

    #[test]
    fn the_download_limit_and_keep_awake_are_saved_and_comments_survive() {
        let before = "# mine\nmax_active = 3 # three\n# end\n";
        let limited = saved(before, download(Some(250)));
        assert_eq!(limited, format!("{before}download_limit_kbps = 250\n"));
        assert_eq!(saved(&limited, download(None)), before);
        assert_eq!(saved(before, download(None)), before);
        assert_eq!(
            saved(
                "download_limit_kbps = 16 # slow\nkeep_awake = true # yes\n",
                SettingsChange {
                    download_limit_kbps: Some(None),
                    keep_awake: Some(false),
                    ..SettingsChange::default()
                }
            ),
            "# slow\nkeep_awake = false # yes\n"
        );
    }

    #[test]
    fn windows_line_endings_and_byte_order_mark_stay() {
        assert_eq!(
            saved("\u{feff}# note\r\nmax_active = 3 # three\r\n", upload(40)),
            "\u{feff}# note\r\nmax_active = 3 # three\r\nupload_limit_kbps = 40\r\n"
        );
    }

    #[test]
    fn a_value_equal_to_the_default_is_still_written() {
        assert_eq!(saved("", upload(100)), "upload_limit_kbps = 100\n");
        assert_eq!(saved("", active(2)), "max_active = 2\n");
    }

    /// The file's content after the lock was set to `adapter` over `before`.
    fn locked(before: &str, adapter: Option<&str>) -> String {
        let home = tempfile::tempdir().expect("temp dir");
        let path = home.path().join("config.toml");
        fs::write(&path, before).expect("write config");
        let config = lock_to(&path, Some(home.path()), adapter).expect("save");
        assert_eq!(config.vpn_adapter.as_deref(), adapter);
        fs::read_to_string(&path).expect("read config")
    }

    #[test]
    fn a_lock_is_added_replaced_and_removed_without_losing_comments() {
        let before = "# mine\nmax_active = 3 # three\n# end\n";
        let added = locked(before, Some("My VPN"));
        assert_eq!(added, format!("{before}vpn_adapter = \"My VPN\"\n"));
        assert_eq!(locked(&added, None), before);
        assert_eq!(
            locked("vpn_adapter = 'a' # work\n", Some("b")),
            "vpn_adapter = \"b\" # work\n"
        );
        assert_eq!(
            locked(
                "# top\n\n# vpn\nvpn_adapter = 'a' # work\n# next\nmax_active = 3\n",
                None
            ),
            "# top\n\n# vpn\n# work\n# next\nmax_active = 3\n"
        );
        assert_eq!(
            locked("\u{feff}# vpn\r\nvpn_adapter = 'a'\r\n# end\r\n", None),
            "\u{feff}# vpn\r\n# end\r\n"
        );
    }

    #[test]
    fn removing_a_lock_that_is_not_there_writes_nothing() {
        let home = tempfile::tempdir().expect("temp dir");
        let path = home.path().join("config.toml");
        lock_to(&path, Some(home.path()), None).expect("nothing to remove");
        assert!(!path.exists());
    }

    #[test]
    fn choices_leave_out_loopback_and_put_usable_adapters_first() {
        let adapter = |name: &str, connected, loopback| Adapter {
            name: name.to_owned(),
            if_type: 6,
            description: String::new(),
            index_v4: None,
            index_v6: None,
            connected,
            addresses: vec!["10.8.0.2".parse().expect("address")],
            dns_servers: Vec::new(),
            has_gateway: false,
            metric: 0,
            loopback,
            weak_host_send: false,
        };
        let listed = choices(vec![
            adapter("away", false, false),
            adapter("loop", true, true),
            adapter("up", true, false),
        ]);
        let named: Vec<_> = listed
            .iter()
            .map(|c| (c.name.as_str(), c.connected, c.problem.is_some()))
            .collect();
        assert_eq!(named, [("up", true, false), ("away", false, true)]);
    }

    #[test]
    fn a_refused_save_leaves_the_file_as_it_was() {
        let home = tempfile::tempdir().expect("temp dir");
        let path = home.path().join("config.toml");
        let valid = "max_active = 3 # three\n";
        let cases = [
            (valid, upload(15), "must be at least 16"),
            (valid, upload(0), "upload_limit_kbps"),
            (valid, download(Some(15)), "must be at least 16"),
            (valid, download(Some(0)), "download_limit_kbps"),
            (valid, active(0), "max_active"),
            ("alowlist = []\n", active(4), "alowlist"),
            ("upload_limit_kbps = 15\n", upload(100), "upload_limit_kbps"),
            ("max_active = \n", active(4), "max_active"),
        ];
        for (before, change, expected) in cases {
            fs::write(&path, before).expect("write config");
            let message = change
                .save_to(&path, Some(home.path()))
                .expect_err(expected)
                .to_string();
            assert!(message.contains(expected), "{before:?}: {message}");
            assert_eq!(fs::read(&path).expect("read config"), before.as_bytes());
        }
    }
}
