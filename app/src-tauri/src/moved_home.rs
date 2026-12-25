//! An app with `MMAGNET_HOME` is a program of its own: a click handed to it never reaches the user's app, nor the other way
//! round, and all it writes is in that folder.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{self, Path};

use tauri::utils::config::{AppDirectoriesOverride, Config};

/// The single-instance plugin tells apps apart by their identifier.
pub fn stand_apart(config: &mut Config, home: &Path) {
    let home = path::absolute(home).unwrap_or_else(|_| home.to_owned());
    let mut hasher = DefaultHasher::new();
    home.hash(&mut hasher);
    config.identifier = format!("{}.home-{:016x}", config.identifier, hasher.finish());
    // Where the web view keeps its files.
    config.app.app_directories_override = Some(AppDirectoriesOverride::Root(home.join("window")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_home_has_an_identifier_of_its_own() {
        let identifier = |home: &str| {
            let mut config = Config {
                identifier: "app".to_owned(),
                ..Config::default()
            };
            stand_apart(&mut config, Path::new(home));
            config.identifier
        };
        assert_ne!(identifier(r"C:\one"), "app");
        assert_eq!(identifier(r"C:\one"), identifier(r"C:\one"));
        assert_ne!(identifier(r"C:\one"), identifier(r"C:\two"));
    }
}
