//! The walk on the `edge` library of synthlib: every track is found, and what the
//! catalog marks as skipped is not, except the empty and the broken audio file, which only tag
//! reading can tell apart.

use std::collections::BTreeSet;
use std::path::Path;

use melodico_scanner::walk::walk;
use synthlib::catalog::{self, Content};

#[test]
fn the_walk_finds_every_track_of_the_edge_library_and_skips_the_junk() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("edge");
    synthlib::edge::build(&root).unwrap();

    let mut tracks = BTreeSet::new();
    let mut skipped = Vec::new();
    for scenario in catalog::scenarios().unwrap() {
        let base = Path::new(&scenario.dir);
        let is_skipped = |path: &str| {
            scenario
                .expect
                .skipped
                .iter()
                .any(|s| Path::new(path).starts_with(s))
        };
        let links = scenario
            .extras
            .iter()
            .filter(|e| matches!(e.content, Content::Link { .. }))
            .map(|e| &e.path);
        for file in scenario.tracks.iter().map(|t| &t.file).chain(links) {
            if !is_skipped(file) {
                tracks.insert(base.join(file).to_str().unwrap().to_owned());
            }
        }
        skipped.extend(scenario.expect.skipped.iter().map(|s| base.join(s)));
    }

    let found = walk(&root);
    assert_eq!(found.unreadable, Vec::<String>::new());
    let paths: BTreeSet<String> = found.files.into_iter().map(|f| f.path).collect();
    let junk: BTreeSet<&str> = paths
        .iter()
        .filter(|p| skipped.iter().any(|s| Path::new(p).starts_with(s)))
        .map(String::as_str)
        .collect();
    assert_eq!(
        junk,
        BTreeSet::from([
            "Varie/2010 – Con sorprese/rotto.mp3",
            "Varie/2010 – Con sorprese/vuoto.flac"
        ])
    );
    let audio: BTreeSet<String> = paths
        .iter()
        .filter(|p| !junk.contains(p.as_str()))
        .cloned()
        .collect();
    assert_eq!(audio, tracks);
}
