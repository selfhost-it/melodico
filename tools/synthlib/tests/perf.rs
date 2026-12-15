//! The `perf100k` profile: 100,000 tracks in 8,000 albums with a fixed layout, seeded, and every
//! file different.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Component, Path, PathBuf};

use synthlib::perf;

#[test]
fn the_plan_has_100k_tracks_in_8000_albums_with_the_layout() {
    let jobs = perf::plan(0, perf::ALBUMS);
    assert_eq!(jobs.len(), 100_000);
    let albums: HashSet<_> = jobs.iter().map(|j| j.path.parent().unwrap()).collect();
    assert_eq!(albums.len(), 8_000);
    for job in &jobs {
        let parts: Vec<_> = job.path.components().map(Component::as_os_str).collect();
        let [_artist, album, file] = parts[..] else {
            panic!(
                "{}: not <Artist>/<Year> – <Album>/<file>",
                job.path.display()
            );
        };
        let (album, file) = (album.to_str().unwrap(), file.to_str().unwrap());
        let year = &album[..4];
        assert!(
            year.parse::<u32>().is_ok() && album[4..].starts_with(" – "),
            "{album}"
        );
        assert!(
            file.as_bytes()[..5].iter().take(2).all(u8::is_ascii_digit) && &file[2..5] == " - ",
            "{file}"
        );
        assert!(file.ends_with(&format!(".{}", job.format.ext)), "{file}");
        assert_eq!(job.tags.year, year.parse().ok());
    }
    // Every format is there, FLAC 16/44.1 for about a third of the albums.
    let formats: HashSet<_> = jobs.iter().map(|j| j.format.name).collect();
    assert_eq!(formats.len(), synthlib::format::FORMATS.len());
    let flac = jobs
        .iter()
        .filter(|j| j.format.name == "flac-16-44")
        .count();
    assert!(
        (30_000..40_000).contains(&flac),
        "{flac} FLAC 16/44.1 tracks"
    );
}

#[test]
fn a_seed_gives_the_same_library_and_every_file_differs() {
    let dir = tempfile::tempdir().unwrap();
    let build = |name: &str, seed| {
        let root = dir.path().join(name);
        assert_eq!(perf::build(&root, seed, 6).unwrap(), 75);
        files(&root)
    };
    let first = build("a", 3);
    assert_eq!(first, build("b", 3), "the same seed gives the same library");
    assert_ne!(
        first.keys().collect::<Vec<_>>(),
        build("c", 4).keys().collect::<Vec<_>>()
    );
    assert_eq!(first.len(), 75, "no base file left behind");
    let contents: HashSet<_> = first.values().collect();
    assert_eq!(contents.len(), first.len(), "every file has its own bytes");
}

/// Every file under `root` with a hash of its bytes, by relative path.
fn files(root: &Path) -> BTreeMap<PathBuf, u64> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let mut hasher = DefaultHasher::new();
                fs::read(&path).unwrap().hash(&mut hasher);
                found.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    hasher.finish(),
                );
            }
        }
    }
    found
}
