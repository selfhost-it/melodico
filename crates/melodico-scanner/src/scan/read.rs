use super::{ScanError, blocking};
use crate::issues::{Issues, Phase};
use crate::plan::Item;
use crate::write::Ready;
use crate::{fingerprint, tags};
use rayon::prelude::*;
use std::path::Path;

/// Reads the tags of a batch, and the fingerprints it lacks, on the worker threads.
pub(crate) async fn read_batch(
    root: &Path,
    batch: Vec<Item>,
    issues: Issues,
) -> Result<Vec<Ready>, ScanError> {
    let root = root.to_path_buf();
    blocking(move || {
        batch
            .into_par_iter()
            .filter_map(|item| {
                let path = root.join(&item.file.path);
                let read = tags::read_classified(&path)
                    .map_err(|(category, error)| (Phase::Tags, category, error))
                    .and_then(|read| {
                        let print = match item.fingerprint {
                            Some(print) => print,
                            None => fingerprint::fingerprint(&path).map_err(|e| {
                                (Phase::Fingerprint, e.kind().into(), e.to_string())
                            })?,
                        };
                        Ok((read, print))
                    });
                match read {
                    Ok((read, fingerprint)) => Some(Ready {
                        id: item.id,
                        file: item.file,
                        fingerprint,
                        read,
                    }),
                    Err((phase, category, e)) => {
                        issues.record(&item.file.path, phase, category);
                        tracing::warn!(path = %item.file.path, error = %e, "scan: cannot read");
                        None
                    }
                }
            })
            .collect()
    })
    .await
}
