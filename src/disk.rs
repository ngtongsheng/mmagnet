//! Room on the disks.

use std::io;
use std::path::Path;

/// Free bytes on the disk that holds `folder`, which need not exist yet.
pub fn free_space(folder: &Path) -> io::Result<u64> {
    let existing = folder.ancestors().find(|folder| folder.exists());
    fs4::available_space(existing.unwrap_or(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_not_there_yet_has_the_room_of_its_disk() {
        let home = tempfile::tempdir().expect("temp dir");
        let free = free_space(&home.path().join("not").join("yet")).expect("free space");
        assert!(free > 0);
    }
}
