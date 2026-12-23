//! The SHA-1 that pieces are checked with. The system's CryptoAPI, which `sha1w` takes on Windows,
//! does not use the processor's SHA instructions there and is about four times slower.

use aws_lc_rs::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY};
use sha1w::ISha1;

pub(crate) struct PieceHash(Context);

impl ISha1 for PieceHash {
    fn new() -> Self {
        Self(Context::new(&SHA1_FOR_LEGACY_USE_ONLY))
    }

    fn update(&mut self, buf: &[u8]) {
        self.0.update(buf);
    }

    fn finish(self) -> [u8; 20] {
        let mut hash = [0; 20];
        hash.copy_from_slice(self.0.finish().as_ref());
        hash
    }
}

#[cfg(test)]
mod tests {
    use sha1w::{ISha1, Sha1};

    use super::PieceHash;

    #[test]
    fn gives_the_same_hash_as_before_for_any_split() {
        let data: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
        for length in [0, 1, 55, 56, 64, 16384, data.len()] {
            let mut before = Sha1::new();
            before.update(&data[..length]);
            let before = before.finish();
            for split in [1, 63, 65536] {
                let mut hash = PieceHash::new();
                data[..length].chunks(split).for_each(|part| hash.update(part));
                assert_eq!(hash.finish(), before, "{length} bytes, {split} at a time");
            }
        }
    }
}
