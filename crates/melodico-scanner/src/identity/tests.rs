use std::collections::HashSet;

use super::{Missing, Probe, by_fingerprint, by_tags, normalize};

fn probe(duration_ms: i64, title: &str, artist: Option<&str>, codec: &str) -> Probe {
    Probe {
        duration_ms,
        title: title.to_owned(),
        artist: artist.map(str::to_owned),
        codec: codec.to_owned(),
        ..Probe::default()
    }
}

fn missing(id: i64, fingerprint: &str, now: bool, probe: Probe) -> Missing {
    Missing {
        id,
        album_id: 1,
        fingerprint: fingerprint.to_owned(),
        now,
        probe,
    }
}

fn neve() -> Probe {
    probe(3000, "Neve", Some("Lena Varo"), "flac")
}

#[test]
fn only_unique_fingerprints_pair() {
    let tracks = [
        missing(1, "a", true, neve()),
        missing(2, "b", false, neve()),
        missing(3, "a", false, neve()),
    ];
    let pairs = by_fingerprint(&["b", "c", "a", "a", "a"], &tracks);
    assert_eq!(pairs, [(0, 1)]);
}

#[test]
fn tags_pair_a_changed_file_with_a_track_missing_since_this_scan() {
    let tracks = [
        missing(1, "x", false, neve()),
        missing(2, "y", true, neve()),
        missing(3, "z", true, neve()),
    ];
    let edited = probe(3900, "  NEVE ", Some("lena  varo"), "flac");
    // Track 2 is taken by rule 3, track 1 has been missing since an earlier scan.
    assert_eq!(
        by_tags(&[(7, edited.clone())], &tracks, &HashSet::from([1])),
        [(7, 2)]
    );
    assert_eq!(
        by_tags(
            &[(7, edited.clone()), (8, edited)],
            &tracks,
            &HashSet::new()
        ),
        []
    );
}

#[test]
fn tags_must_all_match() {
    let tracks = [missing(1, "x", true, neve())];
    for other in [
        probe(4001, "Neve", Some("Lena Varo"), "flac"),
        probe(1999, "Neve", Some("Lena Varo"), "flac"),
        probe(3000, "Neve 2", Some("Lena Varo"), "flac"),
        probe(3000, "Neve", Some("Miro Sol"), "flac"),
        probe(3000, "Neve", None, "flac"),
        probe(3000, "Neve", Some("Lena Varo"), "mp3"),
    ] {
        assert_eq!(
            by_tags(&[(0, other.clone())], &tracks, &HashSet::new()),
            Vec::<(usize, usize)>::new(),
            "{other:?}"
        );
    }
    assert_eq!(
        by_tags(
            &[(0, probe(4000, "neve", Some("LENA VARO"), "flac"))],
            &tracks,
            &HashSet::new()
        ),
        [(0, 0)]
    );
}

#[test]
fn normalize_folds_case_and_spaces() {
    assert_eq!(normalize(" Crème\tBRÛLÉE  dolce "), "crème brûlée dolce");
}

#[test]
fn an_older_recording_needs_full_tags_and_the_same_album_folder() {
    let old = Probe {
        number: Some(7),
        album: Some("Snow".into()),
        directory: "Artist/Snow".into(),
        ..neve()
    };
    let tracks = [missing(1, "a", false, old.clone())];
    let new = [(
        0,
        Probe {
            codec: "mp3".into(),
            ..old.clone()
        },
    )];
    assert_eq!(by_tags(&new, &tracks, &HashSet::new()), [(0, 0)]);
    for probe in [
        Probe {
            number: None,
            ..old.clone()
        },
        Probe {
            album: None,
            ..old.clone()
        },
        Probe {
            directory: "Artist/Different".into(),
            ..old
        },
    ] {
        assert_eq!(by_tags(&[(0, probe)], &tracks, &HashSet::new()), []);
    }
}
