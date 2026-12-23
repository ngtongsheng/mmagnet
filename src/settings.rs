//! Changes the settings that rsmagnet itself may change in `config.toml`, and nothing else in it.

use std::fs;
use std::io;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Value};

use crate::config::{Config, ConfigError, Location, read_text};
use crate::worker::queue::write_atomically;

/// New values for `config.toml`; `None` leaves a setting as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SettingsChange {
    pub upload_limit_kbps: Option<u32>,
    pub max_active: Option<u32>,
}

impl SettingsChange {
    /// Writes the change into the file that [`Config::load`] reads and returns the settings it now
    /// holds. A file that is invalid, or would become so, is not touched.
    pub fn save(&self) -> Result<Config, ConfigError> {
        let location = Location::find()?;
        self.save_to(&location.file, location.home.as_deref())
    }

    fn save_to(&self, path: &Path, home: Option<&Path>) -> Result<Config, ConfigError> {
        let text = read_text(path)?;
        Config::parse(&text, path, home)?;
        let changed = self
            .apply(&text)
            .map_err(|e| ConfigError::Write(path.to_owned(), io::Error::other(e)))?;
        let config = Config::parse(&changed, path, home)?;
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| write_atomically(path, changed.as_bytes()))
            .map_err(|e| ConfigError::Write(path.to_owned(), e))?;
        Ok(config)
    }

    fn apply(&self, text: &str) -> Result<String, toml_edit::TomlError> {
        let mut document: DocumentMut = text.parse()?;
        for (key, new) in [
            ("upload_limit_kbps", self.upload_limit_kbps),
            ("max_active", self.max_active),
        ] {
            if let Some(new) = new {
                set(&mut document, key, i64::from(new).into());
            }
        }
        Ok(as_written_before(text, document.to_string()))
    }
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
        let folder = home.path().join("new").join("rsmagnet");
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

    #[test]
    fn a_refused_save_leaves_the_file_as_it_was() {
        let home = tempfile::tempdir().expect("temp dir");
        let path = home.path().join("config.toml");
        let valid = "max_active = 3 # three\n";
        let cases = [
            (valid, upload(15), "must be at least 16"),
            (valid, upload(0), "upload_limit_kbps"),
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
