//! The fingerprint of a file: its size and the xxh3-128 of three blocks of
//! 32 KiB at 25%, 50% and 75% of it. Tags sit at the start or the end of a file, so the blocks
//! hold audio: a file that only moved keeps its fingerprint.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use twox_hash::XxHash3_128;

const BLOCK: u64 = 32 * 1024;

/// `<size>:<xxh3-128 in hex>`.
pub fn fingerprint(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let mut blocks = Vec::new();
    for quarter in 1..=3 {
        file.seek(SeekFrom::Start(size * quarter / 4))?;
        (&mut file).take(BLOCK).read_to_end(&mut blocks)?;
    }
    Ok(format!("{size}:{:032x}", XxHash3_128::oneshot(&blocks)))
}

#[cfg(test)]
mod tests;
