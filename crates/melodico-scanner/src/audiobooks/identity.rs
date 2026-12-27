//! Match a scan to the stored books and files before making any changes.
use std::collections::{BTreeMap, HashMap, HashSet};

use super::store::{Stored, StoredFile};
use super::{Book, Catalog};
use crate::{Scope, credits::norm};

pub(super) struct Match<'a> {
    pub previous: Option<&'a Stored>,
    pub file_ids: Vec<Option<i64>>,
}

pub(super) struct Plan<'a> {
    /// One entry per scanned book, in scan order.
    pub matches: Vec<Match<'a>>,
    /// Release moved and missing paths before writing any book, including simultaneous swaps.
    pub release: Vec<i64>,
    pub missing: usize,
    pub present: usize,
}

pub(super) fn plan<'a>(old: &'a [Stored], catalog: &Catalog, scope: &Scope) -> Plan<'a> {
    let protected: HashSet<_> = old
        .iter()
        .filter(|book| {
            catalog.inaccessible(&book.folder) || catalog.failures.contains(&book.folder)
        })
        .map(|book| book.folder.as_str())
        .collect();
    let ids = book_ids(old, &catalog.books, &protected, scope);
    let seen: HashSet<_> = ids.iter().flatten().copied().collect();
    let by_id: BTreeMap<_, _> = old.iter().map(|book| (book.id, book)).collect();
    let mut missing = 0;
    let mut release = Vec::new();
    let mut matches = Vec::with_capacity(ids.len());
    for (id, book) in ids.into_iter().zip(&catalog.books) {
        let previous = id.and_then(|id| by_id.get(&id).copied());
        let file_ids = if let Some(previous) = previous {
            let ids = file_ids(&previous.files, book);
            if previous.present {
                missing += previous.files.len() - ids.iter().flatten().count();
            }
            if previous.folder != book.folder {
                release.push(previous.id);
            }
            ids
        } else {
            vec![None; book.files.len()]
        };
        matches.push(Match { previous, file_ids });
    }
    let mut present = 0;
    for book in old.iter().filter(|book| book.present) {
        present += book.files.len();
        if scope.contains(&book.folder)
            && !seen.contains(&book.id)
            && !protected.contains(book.folder.as_str())
        {
            missing += book.files.len();
            release.push(book.id);
        }
    }
    Plan {
        matches,
        release,
        missing,
        present,
    }
}

/// Ignore file order, but keep every occurrence of a repeated fingerprint.
fn signature<'a>(fingerprints: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut keys: Vec<_> = fingerprints.collect();
    keys.sort_unstable();
    keys
}

impl Book {
    fn signature(&self) -> Vec<&str> {
        signature(self.files.iter().map(|file| file.fingerprint.as_str()))
    }
}

impl Stored {
    fn signature(&self) -> Vec<&str> {
        signature(self.files.iter().map(|file| file.fingerprint.as_str()))
    }

    fn matches_retagged_file(&self, book: &Book) -> bool {
        let ([old], [file]) = (self.files.as_slice(), book.files.as_slice()) else {
            return false;
        };
        if old.path != file.path
            || self.duration_ms.abs_diff(file.duration_ms) > 50
            || norm(&self.title) != norm(&book.meta.title)
            || book.meta.authors.is_empty()
        {
            return false;
        }
        let authors = serde_json::from_str::<Vec<String>>(&self.authors).unwrap_or_default();
        authors.iter().map(|author| norm(author)).eq(book
            .meta
            .authors
            .iter()
            .map(|author| norm(author)))
    }
}

/// Keep unchanged copies separate. A unique content match wins over a different book now at
/// the old path. Same-path edits can match by shared content or unchanged single-file metadata.
/// Without a match with the book now in its folder, shared content also brings back a hidden one,
/// which can have lost its files in more than one scan.
fn book_ids(
    old: &[Stored],
    books: &[Book],
    protected: &HashSet<&str>,
    scope: &Scope,
) -> Vec<Option<i64>> {
    let paths: HashMap<_, _> = old
        .iter()
        .filter(|book| book.present)
        .map(|book| (book.folder.as_str(), book))
        .collect();
    let mut ids: Vec<_> = books
        .iter()
        .map(|book| {
            paths
                .get(book.folder.as_str())
                .filter(|prior| prior.signature() == book.signature())
                .map(|prior| prior.id)
        })
        .collect();
    let mut used: HashSet<_> = ids.iter().flatten().copied().collect();
    let mut candidates = BTreeMap::<_, Vec<_>>::new();
    let mut destinations = BTreeMap::<_, Vec<_>>::new();
    for book in old.iter().filter(|b| {
        !used.contains(&b.id)
            && !protected.contains(b.folder.as_str())
            && (!b.present || scope.contains(&b.folder))
    }) {
        candidates
            .entry(book.signature())
            .or_default()
            .push(book.id);
    }
    for (index, book) in books
        .iter()
        .enumerate()
        .filter(|(index, _)| ids[*index].is_none())
    {
        destinations
            .entry(book.signature())
            .or_default()
            .push(index);
    }
    for (signature, to) in destinations {
        if let [index] = to.as_slice()
            && let Some([id]) = candidates.get(&signature).map(Vec::as_slice)
        {
            ids[*index] = Some(*id);
            used.insert(*id);
        }
    }
    let mut hidden = HashMap::<_, Vec<_>>::new();
    for book in old.iter().filter(|book| !book.present) {
        hidden.entry(book.folder.as_str()).or_default().push(book);
    }
    for (id, book) in ids.iter_mut().zip(books).filter(|(id, _)| id.is_none()) {
        let folder = book.folder.as_str();
        let present = paths
            .get(folder)
            .filter(|prior| shares_content(prior, book) || prior.matches_retagged_file(book));
        // Of more than one, the newest.
        let hidden = hidden.get(folder).into_iter().flatten().rev();
        let hidden = hidden.filter(|prior| shares_content(prior, book));
        let mut priors = present.into_iter().chain(hidden);
        if let Some(prior) = priors.find(|prior| !used.contains(&prior.id)) {
            used.insert(prior.id);
            *id = Some(prior.id);
        }
    }
    ids
}

fn shares_content(prior: &Stored, book: &Book) -> bool {
    let keys: HashSet<_> = prior
        .files
        .iter()
        .map(|file| file.fingerprint.as_str())
        .collect();
    book.files
        .iter()
        .any(|file| keys.contains(file.fingerprint.as_str()))
}

fn file_ids(old: &[StoredFile], book: &Book) -> Vec<Option<i64>> {
    if old
        .iter()
        .map(|f| &f.path)
        .eq(book.files.iter().map(|f| &f.path))
    {
        return old.iter().map(|f| Some(f.id)).collect();
    }
    // A book contains only the direct children of one folder. Names are unique.
    // An exact path wins regardless of content. After a folder move a matching
    // name also needs matching content. Neither pass can consume another name.
    let mut names: HashMap<_, _> = old.iter().map(|file| (name(&file.path), file)).collect();
    let mut ids: Vec<_> = book
        .files
        .iter()
        .map(|file| {
            let key = name(&file.path);
            let prior = names.get(key)?;
            if prior.path == file.path || prior.fingerprint == file.fingerprint {
                names.remove(key).map(|file| file.id)
            } else {
                None
            }
        })
        .collect();
    if !names.is_empty() && ids.iter().any(Option::is_none) {
        // Pop candidates in the same order as the previous playback list.
        let mut candidates = HashMap::<_, Vec<i64>>::new();
        for file in old
            .iter()
            .rev()
            .filter(|file| names.contains_key(name(&file.path)))
        {
            candidates
                .entry(file.fingerprint.as_str())
                .or_default()
                .push(file.id);
        }
        for (id, file) in ids
            .iter_mut()
            .zip(&book.files)
            .filter(|(id, _)| id.is_none())
        {
            *id = candidates
                .get_mut(file.fingerprint.as_str())
                .and_then(Vec::pop);
        }
    }
    ids
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests;
