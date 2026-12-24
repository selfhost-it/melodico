use super::*;

// The former three-pass lookup, with input in stored playback order.
fn reference(old: &[StoredFile], book: &Book) -> Vec<Option<i64>> {
    let paths: HashMap<_, _> = old
        .iter()
        .map(|file| (file.path.as_str(), file.id))
        .collect();
    let mut ids: Vec<_> = book
        .files
        .iter()
        .map(|file| paths.get(file.path.as_str()).copied())
        .collect();
    let mut used: HashSet<_> = ids.iter().flatten().copied().collect();
    for same_name in [true, false] {
        for (index, file) in book.files.iter().enumerate() {
            if ids[index].is_some() {
                continue;
            }
            if let Some(prior) = old.iter().find(|prior| {
                prior.fingerprint == file.fingerprint
                    && !used.contains(&prior.id)
                    && (!same_name || name(&prior.path) == name(&file.path))
            }) {
                ids[index] = Some(prior.id);
                used.insert(prior.id);
            }
        }
    }
    ids
}

#[test]
fn copies_replacements_reversals_and_simultaneous_moves_follow_the_same_order() {
    for old_folder in ["from", "to"] {
        for size in 1..=12 {
            for rotation in 0..size {
                let keys: Vec<_> = (0..size).map(|i| ["x", "y", "x"][i % 3]).collect();
                let mut old = stored(1, old_folder, &keys);
                old.files.rotate_left(rotation);
                let mut scanned = book("to", &keys);
                scanned.files.reverse();
                for (i, file) in scanned.files.iter_mut().enumerate() {
                    if i % 3 == 0 {
                        file.path = format!("to/renamed-{i}.mp3");
                    }
                    if i % 4 == 0 {
                        "replaced".clone_into(&mut file.fingerprint);
                    }
                }
                let actual = file_ids(&old.files, &scanned);
                assert_eq!(actual, reference(&old.files, &scanned));
                assert_eq!(
                    actual.iter().flatten().collect::<HashSet<_>>().len(),
                    actual.iter().flatten().count()
                );
            }
        }
    }
    let old = [
        stored(1, "A", &["x", "x", "y"]),
        stored(2, "B", &["x", "y"]),
    ];
    let scanned = catalog(vec![book("B", &["x", "y", "x"]), book("A", &["y", "x"])]);
    let matched = plan(&old, &scanned, &Scope::Full);
    assert_eq!(ids(&matched), [Some(1), Some(2)]);
    assert_eq!(matched.missing, 0);
    for ((entry, prior), book) in matched.matches.iter().zip(&old).zip(&scanned.books) {
        assert_eq!(entry.file_ids, reference(&prior.files, book));
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "isolated timing of file matching with synthetic books"]
fn matching_profile() {
    use std::{fs, hint::black_box, time::Instant};
    let size: usize = std::env::var("FILES").unwrap().parse().unwrap();
    let scenario = std::env::var("SCENARIO").unwrap();
    let variant = std::env::var("LOOKUP").unwrap();
    let keys: Vec<_> = (0..size).map(|i| ["x", "y", "x"][i % 3]).collect();
    let old = stored(1, "old", &keys);
    let mut scanned = book(if scenario == "move" { "new" } else { "old" }, &keys);
    if scenario == "move" {
        scanned.files.reverse();
        for (index, file) in scanned.files.iter_mut().step_by(2).enumerate() {
            file.path = format!("new/moved-{index}.mp3");
        }
    }
    let lookup = match variant.as_str() {
        "original" => reference,
        "candidate" => file_ids,
        _ => panic!("unknown lookup"),
    };
    let rss = |field: &str| -> u64 {
        fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let count = if size < 10 { 100_000 } else { 30 };
    let initial = rss("VmRSS:");
    fs::write("/proc/self/clear_refs", "5").unwrap();
    let start = Instant::now();
    for _ in 0..count {
        black_box(lookup(black_box(&old.files), black_box(&scanned)));
    }
    let ns = start.elapsed().as_nanos() / count;
    let peak = rss("VmHWM:");
    std::thread::sleep(std::time::Duration::from_millis(100));
    let idle = rss("VmRSS:");
    println!("lookup {variant} {scenario} {size} {count} {ns} {initial} {peak} {idle}");
}
