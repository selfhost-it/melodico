mod differential;

use super::*;
use crate::audiobooks::metadata::{File, Metadata};
use crate::covers::Cover;

fn ids(plan: &Plan<'_>) -> Vec<Option<i64>> {
    plan.matches
        .iter()
        .map(|entry| entry.previous.map(|book| book.id))
        .collect()
}

fn stored(id: i64, folder: &str, keys: &[&str]) -> Stored {
    Stored {
        id,
        folder: folder.into(),
        present: true,
        title: folder.into(),
        authors: "[]".into(),
        duration_ms: 0,
        files: (1..)
            .zip(keys)
            .map(|(index, key)| StoredFile {
                id: id * 10 + index,
                book_id: id,
                ord: index - 1,
                path: format!("{folder}/{index}.mp3"),
                fingerprint: (*key).into(),
            })
            .collect(),
    }
}

fn book(folder: &str, keys: &[&str]) -> Book {
    let files: Vec<_> = (1..)
        .zip(keys)
        .map(|(index, key)| File {
            path: format!("{folder}/{index}.mp3"),
            fingerprint: (*key).into(),
            ..File::default()
        })
        .collect();
    Book {
        portable_chapters: false,
        folder: folder.into(),
        meta: Metadata {
            title: folder.into(),
            ..Metadata::default()
        },
        files,
        cover: Cover::NONE,
    }
}

fn catalog(books: Vec<Book>) -> Catalog {
    Catalog {
        files: books.iter().map(|b| b.files.len()).sum(),
        books,
        failures: HashSet::new(),
        unreadable: Vec::new(),
        empty_root: false,
        root_readable: true,
    }
}

#[test]
fn unchanged_copies_claim_their_ids_before_unique_moves() {
    let old = [stored(1, "A", &["x"]), stored(2, "B", &["x"])];
    let mut scan = catalog(vec![book("C", &["x"]), book("A", &["x"])]);
    let matched = plan(&old, &scan, &Scope::Full);
    assert_eq!(ids(&matched), [Some(2), Some(1)]);
    assert_eq!(matched.release, [2]);
    assert_eq!(matched.missing, 0);

    scan.books[1] = book("D", &["x"]);
    let ambiguous = plan(&old, &scan, &Scope::Full);
    assert_eq!(ids(&ambiguous), [None, None]);
    assert_eq!(ambiguous.missing, 2);
}

#[test]
fn repeated_fingerprints_count_and_prefer_matching_names_after_a_move() {
    let old = [
        stored(1, "A", &["x", "y", "x"]),
        stored(2, "B", &["x", "y"]),
    ];
    let scan = catalog(vec![book("C", &["y", "x", "x"]), book("D", &["y", "x"])]);
    let matched = plan(&old, &scan, &Scope::Full);
    assert_eq!(ids(&matched), [Some(1), Some(2)]);
    assert_eq!(matched.missing, 0);
    assert_eq!(
        file_ids(&old[0].files, &scan.books[0]),
        [Some(12), Some(11), Some(13)]
    );
}

#[test]
fn a_hidden_book_comes_back_to_its_folder_with_some_of_its_files() {
    let hidden = |id, keys: &[&str]| Stored {
        present: false,
        ..stored(id, "A", keys)
    };
    let found = |old: &[Stored], book| ids(&plan(old, &catalog(vec![book]), &Scope::Full));
    let old = [hidden(1, &["x", "y"]), hidden(2, &["z"])];
    assert_eq!(found(&old, book("A", &["w", "x", "y"])), [Some(1)]);
    assert_eq!(found(&old, book("A", &["y"])), [Some(1)]);
    // Another book, and some of the files in another folder.
    assert_eq!(found(&old, book("A", &["w"])), [None]);
    assert_eq!(found(&old, book("B", &["w", "x"])), [None]);
    // The book in the folder now comes first, then the newest of the hidden ones.
    let old = [
        hidden(1, &["x", "y"]),
        hidden(2, &["x"]),
        stored(3, "A", &["z"]),
    ];
    assert_eq!(found(&old, book("A", &["x", "z"])), [Some(3)]);
    assert_eq!(found(&old, book("A", &["w", "x"])), [Some(2)]);
}

#[test]
fn only_unprotected_losses_in_scope_count_against_the_guard() {
    let old = [
        stored(1, "A", &["x", "x"]),
        stored(2, "B", &["y"]),
        stored(3, "C", &["z"]),
        stored(4, "D", &["w"]),
        stored(5, "E", &["v"]),
    ];
    let mut scan = catalog(vec![book("A", &["x"]), book("F", &["y"])]);
    scan.failures.insert("B".into());
    scan.unreadable.push("C".into());
    let scope = Scope::partial(["A", "B", "C", "D", "F"].map(String::from));
    let matched = plan(&old, &scan, &scope);
    assert_eq!(ids(&matched), [Some(1), None]);
    assert_eq!(matched.release, [4]);
    assert_eq!((matched.missing, matched.present), (2, 6));
}
