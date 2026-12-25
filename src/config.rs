//! User settings from `config.toml`. Every key is optional; an unknown key or bad value is an error.

use std::fmt;
use std::fs;
use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::safety::allowlist::Allowlist;

const APP_DIR: &str = "mmagnet";
const HOME_OVERRIDE: &str = "MMAGNET_HOME";
const DEFAULT_UPLOAD_LIMIT_KBPS: NonZeroU32 = NonZeroU32::new(100).unwrap();
/// librqbit drops a peer that asks for a 16 KiB block when one second of the cap cannot hold it.
pub const MIN_UPLOAD_LIMIT_KBPS: u32 = 16;
/// The engine's limiter fails if one second of the cap cannot hold one 16 KiB block.
pub const MIN_DOWNLOAD_LIMIT_KBPS: u32 = 16;
const DEFAULT_MAX_ACTIVE: NonZeroUsize = NonZeroUsize::new(2).unwrap();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Each job downloads into its own folder below this one.
    pub quarantine_dir: PathBuf,
    /// Passed files land in `<output_dir>/<torrent name>/`.
    pub output_dir: PathBuf,
    /// The background worker's own files: queue, DHT table, lock. Never shared between two installs.
    pub state_dir: PathBuf,
    pub allowlist: Allowlist,
    pub upload_limit_kbps: NonZeroU32,
    /// `None` is no limit.
    pub download_limit_kbps: Option<NonZeroU32>,
    pub max_active: NonZeroUsize,
    /// Keeps the PC from sleeping while a download moves. Read on every system, used on Windows.
    pub keep_awake: bool,
    /// The network adapter that all traffic is held to, as Windows names it. `None` is no lock.
    pub vpn_adapter: Option<String>,
}

#[derive(Debug)]
pub enum ConfigError {
    Read(PathBuf, io::Error),
    /// The message names the offending key and line.
    Parse(PathBuf, toml::de::Error),
    BadValue {
        key: &'static str,
        problem: String,
    },
    Write(PathBuf, io::Error),
    /// The OS reports no such folder, so the key has no default.
    NoDefaultFolder(&'static str),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(path, e) => write!(f, "cannot read {}: {e}", path.display()),
            Self::Parse(path, e) => write!(f, "{}: {e}", path.display()),
            Self::BadValue { key, problem } => write!(f, "config key `{key}`: {problem}"),
            Self::Write(path, e) => write!(f, "cannot write {}: {e}", path.display()),
            Self::NoDefaultFolder(what) => write!(f, "the system reports no {what} folder"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    quarantine_dir: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    allowlist: Option<Vec<String>>,
    upload_limit_kbps: Option<NonZeroU32>,
    download_limit_kbps: Option<NonZeroU32>,
    max_active: Option<NonZeroUsize>,
    keep_awake: Option<bool>,
    vpn_adapter: Option<String>,
}

impl Config {
    /// The `config.toml` that [`Config::load`] reads, whether or not it exists.
    pub fn file() -> Result<PathBuf, ConfigError> {
        Ok(Location::find()?.file)
    }

    /// Reads `config.toml` from the user's config folder. `MMAGNET_HOME` moves the config file and
    /// all other folders into one folder, for tests.
    pub fn load() -> Result<Self, ConfigError> {
        let location = Location::find()?;
        Self::load_from(&location.file, location.home.as_deref())
    }

    fn load_from(path: &Path, home: Option<&Path>) -> Result<Self, ConfigError> {
        Self::parse(&read_text(path)?, path, home)
    }

    /// What `text` means as the content of the file at `path`.
    pub(crate) fn parse(text: &str, path: &Path, home: Option<&Path>) -> Result<Self, ConfigError> {
        let file = toml::from_str(text).map_err(|e| ConfigError::Parse(path.to_owned(), e))?;
        Self::resolve(file, home)
    }

    fn resolve(file: ConfigFile, home: Option<&Path>) -> Result<Self, ConfigError> {
        // The file's own values come first: a folder that the OS does not report must not hide
        // what is wrong in the file.
        for (key, path) in [
            ("quarantine_dir", &file.quarantine_dir),
            ("output_dir", &file.output_dir),
        ] {
            if let Some(path) = path {
                require_absolute(key, path)?;
            }
        }
        for (key, limit, least) in [
            (
                "upload_limit_kbps",
                file.upload_limit_kbps,
                MIN_UPLOAD_LIMIT_KBPS,
            ),
            (
                "download_limit_kbps",
                file.download_limit_kbps,
                MIN_DOWNLOAD_LIMIT_KBPS,
            ),
        ] {
            if limit.is_some_and(|limit| limit.get() < least) {
                return Err(ConfigError::BadValue {
                    key,
                    problem: format!("must be at least {least}"),
                });
            }
        }
        if let Some(name) = &file.vpn_adapter
            && name.trim().is_empty()
        {
            return Err(ConfigError::BadValue {
                key: "vpn_adapter",
                problem: "must not be empty; leave the key out for no lock".to_owned(),
            });
        }
        let allowlist = file
            .allowlist
            .map(checked_allowlist)
            .transpose()?
            .unwrap_or_default();

        let (quarantine_dir, output_dir, state_dir) = match home {
            Some(home) => (
                home.join("quarantine"),
                home.join("output"),
                home.join("state"),
            ),
            None => (
                or_default(file.quarantine_dir, "local data", || {
                    Some(dirs::data_local_dir()?.join(APP_DIR).join("quarantine"))
                })?,
                or_default(file.output_dir, "Downloads", || {
                    Some(dirs::download_dir()?.join(APP_DIR))
                })?,
                or_default(None, "local data", || {
                    Some(dirs::data_local_dir()?.join(APP_DIR).join("state"))
                })?,
            ),
        };
        require_absolute("quarantine_dir", &quarantine_dir)?;
        require_absolute("output_dir", &output_dir)?;
        if quarantine_dir.starts_with(&output_dir) || output_dir.starts_with(&quarantine_dir) {
            return Err(ConfigError::BadValue {
                key: "quarantine_dir",
                problem: "must not contain, or be inside, `output_dir`".to_owned(),
            });
        }
        Ok(Self {
            quarantine_dir,
            output_dir,
            state_dir,
            allowlist,
            upload_limit_kbps: file.upload_limit_kbps.unwrap_or(DEFAULT_UPLOAD_LIMIT_KBPS),
            download_limit_kbps: file.download_limit_kbps,
            max_active: file.max_active.unwrap_or(DEFAULT_MAX_ACTIVE),
            keep_awake: file.keep_awake.unwrap_or(true),
            vpn_adapter: file.vpn_adapter,
        })
    }
}

/// Where `config.toml` is, and the folder that `MMAGNET_HOME` moves everything into.
pub(crate) struct Location {
    pub(crate) file: PathBuf,
    pub(crate) home: Option<PathBuf>,
}

impl Location {
    pub(crate) fn find() -> Result<Self, ConfigError> {
        let home = moved_home();
        let config_dir = match &home {
            Some(home) => home.clone(),
            None => dirs::config_dir()
                .ok_or(ConfigError::NoDefaultFolder("config"))?
                .join(APP_DIR),
        };
        Ok(Self {
            file: config_dir.join("config.toml"),
            home,
        })
    }
}

/// A file that does not exist reads as empty: every key is optional.
pub(crate) fn read_text(path: &Path) -> Result<String, ConfigError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(ConfigError::Read(path.to_owned(), e)),
    }
}

/// The folder whose `.torrent` files the interface lists. It is no setting of `config.toml`, but
/// `MMAGNET_HOME` moves it like the other folders.
pub fn downloads_dir() -> Option<PathBuf> {
    downloads_in(moved_home())
}

/// The folder that `MMAGNET_HOME` moves everything into, if it is set.
pub fn moved_home() -> Option<PathBuf> {
    std::env::var_os(HOME_OVERRIDE).map(PathBuf::from)
}

fn downloads_in(home: Option<PathBuf>) -> Option<PathBuf> {
    match home {
        Some(home) => Some(home.join("Downloads")),
        None => dirs::download_dir(),
    }
}

fn or_default(
    configured: Option<PathBuf>,
    folder: &'static str,
    default: impl FnOnce() -> Option<PathBuf>,
) -> Result<PathBuf, ConfigError> {
    configured
        .or_else(default)
        .ok_or(ConfigError::NoDefaultFolder(folder))
}

fn require_absolute(key: &'static str, path: &Path) -> Result<(), ConfigError> {
    if path.is_absolute() {
        return Ok(());
    }
    Err(ConfigError::BadValue {
        key,
        problem: format!("{} is not an absolute path", path.display()),
    })
}

/// An entry with a dot could never match a file's final extension, so it is a typo worth reporting.
fn checked_allowlist(extensions: Vec<String>) -> Result<Allowlist, ConfigError> {
    if let Some(bad) = extensions
        .iter()
        .find(|e| e.is_empty() || !e.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Err(ConfigError::BadValue {
            key: "allowlist",
            problem: format!("{bad:?} is not an extension; write \"mkv\", without a dot"),
        });
    }
    Ok(Allowlist::new(extensions))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str, home: Option<&Path>) -> Result<Config, ConfigError> {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.toml");
        fs::write(&path, text).expect("write config");
        Config::load_from(&path, home)
    }

    #[test]
    fn a_missing_file_means_defaults() {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path();
        let config = Config::load_from(&home.join("config.toml"), Some(home)).expect("defaults");
        assert_eq!(
            config,
            Config {
                quarantine_dir: home.join("quarantine"),
                output_dir: home.join("output"),
                state_dir: home.join("state"),
                allowlist: Allowlist::default(),
                upload_limit_kbps: NonZeroU32::new(100).expect("nonzero"),
                download_limit_kbps: None,
                max_active: NonZeroUsize::new(2).expect("nonzero"),
                keep_awake: true,
                vpn_adapter: None,
            }
        );
    }

    #[test]
    fn the_listed_downloads_folder_moves_with_the_home() {
        let home = tempfile::tempdir().expect("temp dir");
        let moved = downloads_in(Some(home.path().to_owned()));
        assert_eq!(moved, Some(home.path().join("Downloads")));
    }

    #[test]
    fn every_key_can_be_overridden() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (quarantine, output) = (dir.path().join("q"), dir.path().join("o"));
        let text = format!(
            "quarantine_dir = '{}'\noutput_dir = '{}'\nallowlist = ['flac']\n\
             upload_limit_kbps = 50\nmax_active = 4\nvpn_adapter = 'My VPN'\n\
             download_limit_kbps = 16\nkeep_awake = false\n",
            quarantine.display(),
            output.display()
        );
        let config = load(&text, None).expect("valid config");
        assert_eq!(
            config,
            Config {
                quarantine_dir: quarantine,
                output_dir: output,
                state_dir: config.state_dir.clone(),
                allowlist: Allowlist::new(["flac"]),
                upload_limit_kbps: NonZeroU32::new(50).expect("nonzero"),
                download_limit_kbps: NonZeroU32::new(16),
                max_active: NonZeroUsize::new(4).expect("nonzero"),
                keep_awake: false,
                vpn_adapter: Some("My VPN".to_owned()),
            }
        );
    }

    #[test]
    fn unknown_keys_and_bad_values_name_the_key() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().display();
        let cases = [
            ("alowlist = ['mkv']".to_owned(), "alowlist"),
            ("max_active = 0".to_owned(), "max_active"),
            ("upload_limit_kbps = 'fast'".to_owned(), "upload_limit_kbps"),
            ("upload_limit_kbps = -1".to_owned(), "upload_limit_kbps"),
            ("upload_limit_kbps = 15".to_owned(), "upload_limit_kbps"),
            ("download_limit_kbps = 15".to_owned(), "download_limit_kbps"),
            ("keep_awake = 'yes'".to_owned(), "keep_awake"),
            ("vpn_adapter = ' '".to_owned(), "vpn_adapter"),
            ("allowlist = ['.mkv']".to_owned(), "allowlist"),
            ("quarantine_dir = 'q'".to_owned(), "quarantine_dir"),
            ("output_dir = 'o'".to_owned(), "output_dir"),
            (
                format!("quarantine_dir = 'q'\noutput_dir = '{root}'"),
                "quarantine_dir",
            ),
            (
                format!("output_dir = 'o'\nquarantine_dir = '{root}'"),
                "output_dir",
            ),
            (
                format!("output_dir = '{root}'\nquarantine_dir = '{root}'"),
                "quarantine_dir",
            ),
        ];
        for (text, key) in cases {
            let message = load(&text, None).expect_err(&text).to_string();
            assert!(message.contains(key), "{text}: {message}");
        }
    }
}
