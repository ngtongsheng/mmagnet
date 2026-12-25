//! Where the desktop app Magnet is installed. `scripts/install.ps1` puts it there.

use std::path::{Path, PathBuf};

/// The program of the installed app, if there is one.
pub fn installed() -> Option<PathBuf> {
    installed_in(&dirs::data_local_dir()?)
}

fn installed_in(local_data: &Path) -> Option<PathBuf> {
    let program = local_data.join(r"Programs\Magnet\Magnet.exe");
    program.is_file().then_some(program)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn only_a_file_at_its_place_is_the_app() {
        let local_data = tempfile::tempdir().expect("temp dir");
        let program = local_data.path().join(r"Programs\Magnet\Magnet.exe");
        assert_eq!(installed_in(local_data.path()), None);

        fs::create_dir_all(&program).expect("folder");
        assert_eq!(installed_in(local_data.path()), None);

        fs::remove_dir(&program).expect("remove");
        fs::write(&program, "").expect("file");
        assert_eq!(installed_in(local_data.path()), Some(program));
    }
}
