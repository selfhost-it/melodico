//! A tag block can grow or shrink at either end of the file. Check the original
//! samples at both possible alignments, before trusting a change of identity tags.

use super::{State, directory, load};
use crate::fingerprint::sample;
use crate::scan::{ScanError, blocking};
use melodico_core::db::Db;
use rustix::fs::{Mode, OFlags, openat};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::Path;

/// Bind the evidence to both fingerprints in case of a concurrent catalog change.
pub(super) type Verified = HashMap<i64, (String, String)>;

/// A document can keep the pre-edit fingerprint across many scans. Retain the
/// link only while each change has matching samples and the same individual
/// release. A binding based on compatible tags alone cannot establish this.
pub(super) fn originals(
    old: &State,
    next: &State,
    previous: &[Option<usize>],
    known: &[Option<usize>],
    verified: &Verified,
) -> BTreeMap<i64, String> {
    next.ids
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let j = previous[i]?;
            let original = next.file["tracks"][known[i]?]["fingerprint"].as_str()?;
            let before = old.tags["tracks"][j]["fingerprint"].as_str()?;
            let after = next.tags["tracks"][i]["fingerprint"].as_str()?;
            if original == after || old.track_releases.get(j)? != next.track_releases.get(i)? {
                return None;
            }
            if original != before && old.verified_originals.get(id)? != original {
                return None;
            }
            if before != after {
                let (from, to) = verified.get(id)?;
                if from != before || to != after {
                    return None;
                }
            }
            Some((*id, original.to_owned()))
        })
        .collect()
}

fn matches(root: &Path, path: &Path, before: &str) -> Option<bool> {
    let (size, hash) = before.split_once(':')?;
    let size = size.parse::<u64>().ok().filter(|n| *n > 0)?;
    let hash = u128::from_str_radix(hash, 16).ok()?;
    let folder = directory(root, path.parent()?).ok()?;
    let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let mut file: File = openat(&folder, path.file_name()?, flags, Mode::empty())
        .ok()?
        .into();
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() == size {
        return None;
    }
    let shift = i128::from(metadata.len()) - i128::from(size);
    Some(
        sample(&mut file, size, shift).ok() == Some(hash)
            || sample(&mut file, size, 0).ok() == Some(hash),
    )
}

/// Only changed recordings in a known album need the extra samples. Use the
/// scanner's actual paths. No document path is ever opened.
pub(super) async fn verify(db: &Db, root: &Path, album: i64) -> Result<Verified, ScanError> {
    let mut tx = db.read().begin().await?;
    let Some(old) = load(&mut tx, album).await? else {
        return Ok(Verified::new());
    };
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", path, fingerprint FROM tracks
           WHERE album_id = ? AND missing_since IS NULL"#,
        album
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let root = root.to_path_buf();
    blocking(move || {
        let previous: HashMap<_, _> = old.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        rows.into_iter()
            .filter_map(|row| {
                let j = *previous.get(&row.id)?;
                let before = old.tags["tracks"][j]["fingerprint"].as_str()?;
                if row.fingerprint == before || !matches(&root, Path::new(&row.path), before)? {
                    return None;
                }
                Some((row.id, (before.to_owned(), row.fingerprint)))
            })
            .collect()
    })
    .await
}
