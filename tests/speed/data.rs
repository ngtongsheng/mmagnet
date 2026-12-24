//! Random data and the .torrent file of it.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{CreateTorrentOptions, create_torrent};

pub const FILE: &str = "speed.mkv";
pub const TORRENT: &str = "speed.torrent";
pub const PIECE_LENGTH: u32 = 1 << 20;

/// Writes both into `folder` and returns the path of the .torrent file.
pub async fn make(folder: &Path, mib: u64, web_seed: Option<String>) -> PathBuf {
    fs::create_dir_all(folder).expect("create the data folder");
    let data = folder.join(FILE);
    write_random(&data, mib).expect("write the data");
    let options = CreateTorrentOptions {
        name: Some(FILE),
        piece_length: Some(PIECE_LENGTH),
        ..Default::default()
    };
    let mut torrent = create_torrent(&data, options, &BlockingSpawner::new(1))
        .await
        .expect("create torrent");
    // An address that ends with a slash gets the file's name appended.
    torrent.meta.url_list.extend(web_seed);
    let path = folder.join(TORRENT);
    fs::write(&path, torrent.as_bytes().expect("encode")).expect("write the torrent");
    path
}

/// An xorshift generator: the data only has to be different in every piece and not compressible.
fn write_random(path: &Path, mib: u64) -> io::Result<()> {
    let mut file = File::create(path)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    // Never zero, which the generator would not leave.
    let mut state = now.expect("clock").as_nanos() as u64 | 1;
    let mut block = vec![0; 1 << 20];
    for _ in 0..mib {
        for word in block.as_chunks_mut::<8>().0 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *word = state.to_le_bytes();
        }
        file.write_all(&block)?;
    }
    Ok(())
}
