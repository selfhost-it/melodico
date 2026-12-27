//! Whether ffmpeg read its file to the end. When a read fails, as on a network disk that drops, ffmpeg ends
//! its output as at the end of the file, and exits well: only its errors tell.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use bytes::BytesMut;
use tokio::io::AsyncReadExt;
use tokio::time::timeout;

use super::process::CHUNK;

/// The formats of which some versions of ffmpeg say the same when the file is only cut short.
const CUT: [&str; 2] = ["wv", "aac"];

/// The file ffmpeg reads.
pub(super) enum Source {
    Path(PathBuf),
    /// Its position is that of ffmpeg.
    Open(File),
}

/// The first failed read reported by ffmpeg. Invalid data alone can mean a damaged frame.
pub(super) fn read_error(errors: &str) -> Option<&str> {
    errors
        .lines()
        .find(|line| line.contains("demuxing") && !line.contains("Invalid data"))
}

impl Source {
    /// An error if a read failed before ffmpeg, which wrote `errors` and exited well, got to the end of the
    /// file. A file that is damaged or cut short has none. Each read takes `limit` at most.
    pub(super) async fn check(self, errors: &str, limit: Duration) -> io::Result<()> {
        if errors.is_empty() {
            return Ok(());
        }
        // Such as "Error during demuxing: Input/output error".
        let told = read_error(errors);
        let shared = matches!(self, Source::Open(_));
        let mut file = match self {
            Source::Open(file) => tokio::fs::File::from_std(file),
            Source::Path(path) => {
                let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
                if let Some(cause) = told
                    && !CUT.iter().any(|name| extension == *name)
                {
                    return Err(io::Error::other(cause));
                }
                timeout(limit, tokio::fs::File::open(path)).await??
            }
        };
        // From where ffmpeg stopped in an open file, else from the start: a read that fails again is the cause.
        let mut rest = false;
        let mut chunk = BytesMut::with_capacity(CHUNK);
        while timeout(limit, file.read_buf(&mut chunk)).await?? > 0 {
            rest = true;
            chunk.clear();
        }
        match told {
            Some(cause) if shared && rest => Err(io::Error::other(cause)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
