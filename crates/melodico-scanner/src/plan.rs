//! What a scan will write: the files to read, with the id of the track each one is, and
//! the tracks that went missing.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use melodico_core::db::Db;
use rayon::prelude::*;

use crate::changes::Changes;
use crate::identity::{self, Probe};
use crate::issues::{Issues, Phase};
use crate::scan::{ScanError, blocking};
use crate::walk::Found;
use crate::write::dir_of;
use crate::{fingerprint, folders, tags};

/// A file to read and write: a track that changed or moved (its id), or a new one.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: Option<i64>,
    pub file: Found,
    pub fingerprint: Option<String>,
}

/// The outcome of the identity rules.
pub struct Plan {
    /// Changed, moved and new files.
    pub items: Vec<Item>,
    /// (old album, new album folder) of each moved track.
    pub moved_to: Vec<(i64, String)>,
    /// Tracks found again at another path.
    pub moved: HashSet<i64>,
    /// Tracks missing since this scan.
    pub gone: Vec<i64>,
    /// New files that could not be read for their fingerprint.
    pub failed: usize,
}

/// Applies the identity rules to `changes`; `was_missing` are the tracks missing since an earlier
/// scan.
pub async fn plan(
    db: &Db,
    root: &Path,
    changes: Changes,
    was_missing: Vec<i64>,
    issues: &Issues,
) -> Result<Plan, ScanError> {
    let root = root.to_path_buf();
    let back: HashSet<i64> = changes.changed.iter().map(|(id, _)| *id).collect();
    // Collected, so that no closure is held across an await: the future of a job must be Send.
    let candidates: Vec<(i64, bool)> = changes
        .missing
        .iter()
        .map(|id| (*id, true))
        .chain(
            was_missing
                .into_iter()
                .filter(|id| !back.contains(id))
                .map(|id| (id, false)),
        )
        .collect();
    let missing = if changes.new.is_empty() {
        Vec::new()
    } else {
        identity::load(db, candidates).await?
    };
    let mut items: Vec<Item> = changes
        .changed
        .into_iter()
        .map(|(id, file)| Item {
            id: Some(id),
            file,
            fingerprint: None,
        })
        .collect();
    if missing.is_empty() {
        // No track to find again (a first scan): the new files are fingerprinted with their tags.
        items.extend(changes.new.into_iter().map(|file| Item {
            id: None,
            file,
            fingerprint: None,
        }));
        return Ok(Plan {
            items,
            moved_to: Vec::new(),
            moved: HashSet::new(),
            gone: changes.missing,
            failed: 0,
        });
    }
    let total = changes.new.len();
    let new = fingerprints(&root, changes.new, issues.clone()).await?;
    let failed = total - new.len();
    let pairs: HashMap<usize, usize> = pair(db, &root, &new, &missing).await?.into_iter().collect();

    let mut moved_to = Vec::new();
    let mut found_again = HashSet::new();
    for (n, (file, print)) in new.into_iter().enumerate() {
        let track = pairs.get(&n).map(|&m| &missing[m]);
        if let Some(track) = track {
            found_again.insert(track.id);
            let album_dir = folders::album_dir(dir_of(&file.path));
            moved_to.push((track.album_id, album_dir.to_owned()));
        }
        items.push(Item {
            id: track.map(|t| t.id),
            file,
            fingerprint: Some(print),
        });
    }
    let gone: Vec<i64> = changes
        .missing
        .into_iter()
        .filter(|id| !found_again.contains(id))
        .collect();
    Ok(Plan {
        items,
        moved_to,
        moved: found_again,
        gone,
        failed,
    })
}

/// The new files with their fingerprints; a file that cannot be read is logged and left out.
pub(crate) async fn fingerprints(
    root: &Path,
    files: Vec<Found>,
    issues: Issues,
) -> Result<Vec<(Found, String)>, ScanError> {
    let root = root.to_path_buf();
    blocking(move || {
        files
            .into_par_iter()
            .filter_map(
                |file| match fingerprint::fingerprint(&root.join(&file.path)) {
                    Ok(print) => Some((file, print)),
                    Err(e) => {
                        issues.record(&file.path, Phase::Fingerprint, e.kind().into());
                        tracing::warn!(path = %file.path, error = %e, "scan: cannot read");
                        None
                    }
                },
            )
            .collect()
    })
    .await
}

/// Pairs of (new file, missing track) by fingerprint (rule 3), then by tags (rule 4).
async fn pair(
    db: &Db,
    root: &Path,
    new: &[(Found, String)],
    missing: &[identity::Missing],
) -> Result<Vec<(usize, usize)>, ScanError> {
    let prints: Vec<&str> = new.iter().map(|(_, print)| print.as_str()).collect();
    let mut pairs = identity::by_fingerprint(&prints, missing);
    // A tie on fingerprints cannot be broken by weaker evidence from tags.
    let old_prints: HashSet<_> = missing.iter().map(|m| m.fingerprint.as_str()).collect();
    let new_prints: HashSet<_> = prints.iter().copied().collect();
    let taken: HashSet<_> = missing
        .iter()
        .enumerate()
        .filter_map(|(i, m)| new_prints.contains(m.fingerprint.as_str()).then_some(i))
        .collect();
    let recent = (0..missing.len()).any(|m| missing[m].now && !taken.contains(&m));
    let retained: HashSet<_> = missing
        .iter()
        .enumerate()
        .filter(|(i, m)| !m.now && !taken.contains(i) && m.probe.has_position())
        .map(|(_, m)| m.probe.directory.as_str())
        .collect();
    let files: Vec<(usize, PathBuf)> = (0..new.len())
        .filter(|n| !old_prints.contains(prints[*n]))
        .filter(|n| recent || retained.contains(folders::album_dir(dir_of(&new[*n].0.path))))
        .map(|n| (n, PathBuf::from(&new[n].0.path)))
        .collect();
    if files.is_empty() {
        return Ok(pairs);
    }
    let root = root.to_path_buf();
    let probes = blocking(move || {
        files
            .into_par_iter()
            .filter_map(|(n, path)| {
                let read = tags::read(&root.join(&path)).ok()?;
                let dir = path.parent()?.to_str()?;
                let probe = Probe {
                    duration_ms: read.audio.duration_ms,
                    artist: read.tags.artists.first().cloned(),
                    codec: read.audio.codec.to_owned(),
                    title: read.title,
                    directory: folders::album_dir(dir).to_owned(),
                    album: read.tags.album,
                    number: read.tags.track,
                    disc: read.tags.disc.or_else(|| folders::disc_of(dir)),
                    release: read.tags.musicbrainz.release,
                };
                Some((n, probe))
            })
            .collect::<Vec<_>>()
    })
    .await?;
    let mut tagged = identity::by_tags(&probes, missing, &taken);
    identity::exclude_existing(db, &probes, missing, &mut tagged).await?;
    pairs.extend(tagged);
    Ok(pairs)
}
