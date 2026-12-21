//! Checks of the directories at startup.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::Config;

/// A file written and removed in `data_dir` to prove it writable.
const PROBE: &str = ".melodico-write-check";

/// The folders of `data_dir`. The database creates `melodico.db`.
const LAYOUT: [&str; 8] = [
    "secrets",
    "cache/images",
    "deezer",
    "openlibrary",
    "radio",
    "playlists/covers",
    "backups",
    "exports",
];

/// Less free space than this in `data_dir` is a warning.
const LOW_SPACE: u64 = 1 << 30;

impl Config {
    /// Creates `data_dir` and its folders if missing and checks that it is writable: the error stops
    /// the startup. `secrets/` is open only to melodico's user (0700).
    ///
    /// The warnings say that `data_dir` has less than 1 GiB free, or that a music or audiobook
    /// folder cannot be read; melodico starts without that folder.
    pub fn check_dirs(&self) -> Result<Vec<String>, String> {
        let data = &self.data_dir;
        writable(data).map_err(|e| format!("data_dir: {} is not writable: {e}", data.display()))?;
        for folder in LAYOUT {
            let dir = data.join(folder);
            fs::create_dir_all(&dir).map_err(|e| format!("data_dir: {}: {e}", dir.display()))?;
        }
        let secrets = data.join("secrets");
        fs::set_permissions(&secrets, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("data_dir: {}: {e}", secrets.display()))?;
        let free = rustix::fs::statvfs(data.as_path())
            .ok()
            .map(|s| s.f_bavail.saturating_mul(s.f_frsize));
        let folders = [
            ("music_dir", &self.music_dir),
            ("audiobooks_dir", &self.audiobooks_dir),
        ];
        Ok(free
            .and_then(|free| low_space(data, free))
            .into_iter()
            .chain(folders.into_iter().filter_map(|(key, dir)| {
                let dir = dir.as_deref()?;
                let error = fs::read_dir(dir).err()?;
                Some(format!(
                    "{key}: {} cannot be read: {error}; melodico starts without it",
                    dir.display()
                ))
            }))
            .collect())
    }
}

#[cfg(test)]
mod tests;

fn writable(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let probe = dir.join(PROBE);
    fs::write(&probe, b"")?;
    fs::remove_file(probe)
}

/// The warning for `free` bytes left in `data_dir`, if they are less than 1 GiB.
fn low_space(data_dir: &Path, free: u64) -> Option<String> {
    (free < LOW_SPACE).then(|| {
        format!(
            "data_dir: {} has {} MiB free, less than 1 GiB",
            data_dir.display(),
            free >> 20
        )
    })
}
