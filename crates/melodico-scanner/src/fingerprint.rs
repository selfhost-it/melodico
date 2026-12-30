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
    opened(File::open(path)?)
}

/// Sample a file opened beneath a pinned media directory without following links.
pub(crate) fn opened(mut file: File) -> io::Result<String> {
    let size = file.metadata()?.len();
    Ok(format!("{size}:{:032x}", sample(&mut file, size, 0)?))
}

/// Hash the original three blocks at the same offsets or shifted by a tag edit.
/// Keep their original lengths even if a small file has acquired a longer tail.
pub(crate) fn sample(file: &mut File, size: u64, shift: i128) -> io::Result<u128> {
    let mut blocks = Vec::new();
    for quarter in 1..=3 {
        let start = i128::from(size) * quarter / 4;
        let offset = u64::try_from(start + shift).map_err(|_| io::ErrorKind::InvalidInput)?;
        file.seek(SeekFrom::Start(offset))?;
        let remain = u64::try_from(i128::from(size) - start).expect("sample lies inside the file");
        let count = BLOCK.min(remain);
        // Even a reported size of zero needs a real read. A read error must
        // prevent cleanup of a missing track that might be back at this path.
        let read = (&mut *file).take(count.max(1)).read_to_end(&mut blocks)? as u64;
        if read < count {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if read > count {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(XxHash3_128::oneshot(&blocks))
}

#[cfg(test)]
mod tests;
