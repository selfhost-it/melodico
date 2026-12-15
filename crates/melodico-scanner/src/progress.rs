//! The progress of a scan, for its job. A scan counts two steps per file: found by the
//! walk, then done (unchanged, or read and written). Until the walk ends the number of files is the
//! estimate, the number of files of the last full scan.

use std::collections::BTreeMap;

use melodico_core::jobs::{Job, Progress};

use crate::scan::Report;

/// Who follows a scan: it gets the progress, and may stop the scan.
pub trait Observer: Sync {
    /// The progress so far.
    fn report(&self, progress: Progress);
    /// True once the scan should stop: it stops at the next batch, leaving the library whole.
    fn cancelled(&self) -> bool;
}

/// Nobody: a scan that only ends.
impl Observer for () {
    fn report(&self, _: Progress) {}

    fn cancelled(&self) -> bool {
        false
    }
}

impl Observer for Job {
    fn report(&self, progress: Progress) {
        Job::report(self, progress);
    }

    fn cancelled(&self) -> bool {
        self.is_cancelled()
    }
}

/// Where a scan is.
pub(crate) struct Status<'a> {
    pub observer: &'a dyn Observer,
    /// The files of the walk once it has ended, the estimate before.
    pub files: Option<usize>,
    pub walked: usize,
    /// Files unchanged, or read and written.
    pub done: usize,
    /// Albums created so far.
    pub albums_added: usize,
}

impl<'a> Status<'a> {
    pub fn new(observer: &'a dyn Observer, estimate: Option<usize>) -> Self {
        Status {
            observer,
            files: estimate,
            walked: 0,
            done: 0,
            albums_added: 0,
        }
    }

    /// Sends the progress with the counters of `report`; 100% once `finished`.
    pub fn send(&self, report: &Report, finished: bool) {
        let percent = match self.files {
            _ if finished => 100,
            Some(files) if files > 0 => {
                let steps = (self.walked + self.done).saturating_mul(100) / (2 * files);
                u8::try_from(steps.min(99)).unwrap_or(99)
            }
            _ => 0,
        };
        self.observer.report(Progress {
            percent,
            message: None,
            counters: counters(report, self.walked, self.done, self.albums_added),
        });
    }
}

/// The counters of a scan, as its job saves them: `files` is also the estimate of the next one,
/// `files_done` the files unchanged, or read and written.
pub fn counters(
    report: &Report,
    files: usize,
    files_done: usize,
    albums_added: usize,
) -> BTreeMap<String, u64> {
    let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    [
        ("files", count(files)),
        ("files_done", count(files_done)),
        ("albums_added", count(albums_added)),
        ("tracks_added", count(report.added)),
        ("tracks_changed", count(report.changed + report.moved)),
        ("tracks_removed", count(report.missing)),
    ]
    .into_iter()
    .map(|(name, n)| (name.to_owned(), n))
    .collect()
}

#[cfg(test)]
mod tests;
