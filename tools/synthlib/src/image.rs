//! Square test images written with ffmpeg: covers and folder images.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::format::run;

/// Writes a 256×256 image of `color` (`#rrggbb`) to `out`; the extension picks the format.
pub fn write(color: &str, out: &Path) -> io::Result<()> {
    let hex = color
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("colour '{color}': expected #rrggbb"),
            )
        })?;
    run(Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i"])
        .arg(format!("color=c=0x{hex}:s=256x256"))
        .args(["-frames:v", "1"])
        .arg(out))
}

/// A JPEG of `color`, for an embedded cover. The intermediate file is `<scratch>.cover.jpg`, so
/// tracks that differ only by extension do not share it.
pub fn jpeg(color: &str, scratch: &Path) -> io::Result<Vec<u8>> {
    let mut path = scratch.as_os_str().to_owned();
    path.push(".cover.jpg");
    let path = PathBuf::from(path);
    write(color, &path)?;
    let bytes = fs::read(&path);
    fs::remove_file(&path)?;
    bytes
}
