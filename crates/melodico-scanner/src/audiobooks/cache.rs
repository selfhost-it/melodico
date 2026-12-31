//! Reuse a successful analysis only for the same file at the same path.
//! The fingerprint alone misses tag edits, and modification times can be restored.
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use melodico_core::db::Db;
use melodico_core::metrics::LibraryKind::Audiobook;
use twox_hash::XxHash3_128;

use super::metadata::{File, Metadata};
use crate::Scope;

// Bump for a change in extraction rules or cache format.
const VERSION: u32 = 3;

#[derive(Default)]
pub(super) struct Cache {
    // Decode the optional analysis separately so invalid UTF-8 only invalidates one entry.
    entries: HashMap<String, Vec<u8>>,
    probe: u128,
}

impl Cache {
    pub async fn load(db: &Db, scope: &Scope) -> sqlx::Result<Self> {
        let mut cache = Self::default();
        match scope {
            Scope::Full => {
                let rows = sqlx::query_as::<_, (String, Vec<u8>)>(
                    "SELECT f.path, f.analysis FROM audiobook_files f
                     JOIN audiobooks b ON b.id=f.book_id
                     WHERE b.missing_since IS NULL AND f.analysis IS NOT NULL",
                )
                .fetch_all(db.read())
                .await?;
                cache.entries.extend(rows);
            }
            Scope::Partial(folders) => {
                for folder in folders {
                    let rows = sqlx::query_as::<_, (String, Vec<u8>)>(
                        "SELECT f.path, f.analysis FROM audiobook_files f
                         JOIN audiobooks b ON b.id=f.book_id
                         WHERE b.missing_since IS NULL AND f.analysis IS NOT NULL
                         AND (b.folder_path=? OR (b.folder_path>=? AND b.folder_path<?))",
                    )
                    .bind(folder)
                    .bind(format!("{folder}/"))
                    .bind(format!("{folder}0"))
                    .fetch_all(db.read())
                    .await?;
                    cache.entries.extend(rows);
                }
            }
        }
        Ok(cache)
    }

    pub fn set_probe(&mut self, version: &[u8]) {
        self.probe = XxHash3_128::oneshot(version);
    }

    pub fn read(
        &mut self,
        root: &Path,
        path: String,
        ffprobe: &Path,
    ) -> Result<(File, Metadata), String> {
        let absolute = root.join(&path);
        let classification = if self.entries.contains_key(&path) {
            "updated"
        } else {
            "read"
        };
        let Some(key) = self.key(&absolute) else {
            return File::read(root, path, ffprobe).inspect(|_| Audiobook.files(classification, 1));
        };
        if let Some(bytes) = self.entries.remove(&path)
            && let Ok(text) = String::from_utf8(bytes)
            && let Some((mut file, meta)) = decode(&text, &key)
            && file.path == path
        {
            Audiobook.files("reused", 1);
            file.analysis = Some(text);
            return Ok((file, meta));
        }
        let (mut file, meta) = File::read(root, path, ffprobe)?;
        // Don't memoize a read that raced a replacement or a tag edit.
        if self.key(&absolute).as_ref() == Some(&key) {
            let payload = serde_json::to_string(&(&file, &meta)).map_err(|e| e.to_string())?;
            let checksum = XxHash3_128::oneshot(payload.as_bytes());
            file.analysis = Some(format!("{key}:{checksum:x}:{payload}"));
        }
        Audiobook.files(classification, 1);
        Ok((file, meta))
    }

    fn key(&self, path: &Path) -> Option<String> {
        // Open even on hits, so loss of read access protects the entire book.
        let stat = fs::File::open(path).ok()?.metadata().ok()?;
        if !stat.is_file() || stat.ctime_nsec() == 0 {
            return None;
        }
        Some(format!(
            "{VERSION}/{:x}/{}/{}/{}/{}/{}/{}/{}",
            self.probe,
            stat.dev(),
            stat.ino(),
            stat.size(),
            stat.mtime(),
            stat.mtime_nsec(),
            stat.ctime(),
            stat.ctime_nsec()
        ))
    }
}

fn decode(text: &str, key: &str) -> Option<(File, Metadata)> {
    let (stamp, rest) = text.split_once(':')?;
    if stamp != key {
        return None;
    }
    let (checksum, payload) = rest.split_once(':')?;
    if u128::from_str_radix(checksum, 16).ok()? != XxHash3_128::oneshot(payload.as_bytes()) {
        return None;
    }
    serde_json::from_str(payload).ok()
}
