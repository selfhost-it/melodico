use serde_json::json;

use super::{File, Match, Method, matches, normalize};
use crate::deezer::models::Track;

/// A Deezer track of disc `disc` at `position`.
fn track(title: &str, duration: u32, disc: u32, position: u32) -> Track {
    serde_json::from_value(json!({
        "id": position, "title": title, "duration": duration, "track_position": position,
        "disk_number": disc, "isrc": null, "artist": {"id": 1, "name": "Halcyon Drive"}
    }))
    .unwrap()
}

/// The tracks of Deezer, one disc, in order.
fn album(tracks: &[(&str, u32)]) -> Vec<Track> {
    (1..)
        .zip(tracks)
        .map(|(n, (title, duration))| track(title, *duration, 1, n))
        .collect()
}

/// A file with the title tag `title` at `number` of disc 1.
fn tagged(title: &str, number: u32, duration: u32) -> File {
    File {
        title: Some(title.to_owned()),
        name: format!("{number:02} - {title}.flac"),
        disc: 1,
        number: Some(number),
        duration,
    }
}

/// A file without tags.
fn untagged(name: &str, duration: u32) -> File {
    File {
        name: name.to_owned(),
        disc: 1,
        duration,
        ..File::default()
    }
}

/// The matches, after checking that no track of Deezer goes to two files.
fn run(files: &[File], tracks: &[Track]) -> Vec<(Option<usize>, Method)> {
    let found = matches(files, tracks);
    let mut used: Vec<usize> = found.iter().filter_map(|m| m.track).collect();
    let count = used.len();
    used.sort_unstable();
    used.dedup();
    assert_eq!(used.len(), count, "a track used twice: {found:?}");
    found
        .into_iter()
        .map(|Match { track, method }| (track, method))
        .collect()
}

#[test]
fn a_complete_album_matches_by_title_whatever_the_order() {
    let tracks = album(&[
        ("Low Light", 238),
        ("Halogen (feat. Mira Sol)", 227),
        ("Neon Tide", 362),
    ]);
    let files = [
        tagged("Neon Tide", 3, 361),
        tagged("Low Light", 1, 238),
        tagged("Halogen", 2, 227),
    ];
    let same = Method::SameTitle;
    assert_eq!(
        run(&files, &tracks),
        [(Some(2), same), (Some(0), same), (Some(1), same)]
    );
}

#[test]
fn files_without_tags_match_by_name_then_by_duration() {
    let tracks = album(&[
        ("Low Light", 238),
        ("Neon Tide", 230),
        ("Halogen", 226),
        ("Glass Harbor", 305),
        ("Coastal Static", 210),
    ]);
    let files = [
        untagged("Track01.flac", 238),
        untagged("neon tide FINAL.flac", 362),
        untagged("04 - Halogen (master).flac", 227),
        untagged("audio_05.flac", 300),
        untagged("coastal static v2.flac", 209),
    ];
    assert_eq!(
        run(&files, &tracks),
        [
            (Some(0), Method::SameDuration),
            (Some(1), Method::FileName),
            (Some(2), Method::FileName),
            (Some(3), Method::DurationNear),
            (Some(4), Method::FileName),
        ]
    );
}

#[test]
fn a_duration_shared_by_several_tracks_is_left_to_check() {
    let tracks = album(&[("One", 200), ("Two", 201), ("Three", 330)]);
    let files = [
        untagged("a.flac", 201),
        untagged("b.flac", 200),
        untagged("c.flac", 330),
    ];
    let found = run(&files, &tracks);
    assert_eq!(
        found,
        [
            (Some(1), Method::DurationTwin),
            (Some(0), Method::DurationTwin),
            (Some(2), Method::SameDuration),
        ]
    );
    assert!(found[0].1.to_check() && !found[2].1.to_check());
    // One file, two tracks as long as it: the closest, to check.
    let found = run(
        &[untagged("x.flac", 200)],
        &album(&[("A", 199), ("B", 202)]),
    );
    assert_eq!(found, [(Some(0), Method::DurationTwin)]);
    // Two files as long as one track: the track is not a twin, the match is close and to check.
    let found = run(
        &[untagged("x.flac", 200), untagged("y.flac", 201)],
        &album(&[("A", 200)]),
    );
    assert_eq!(
        found,
        [(Some(0), Method::DurationNear), (None, Method::None)]
    );
}

#[test]
fn a_bonus_file_and_a_track_only_on_deezer_stay_apart() {
    let tracks = album(&[("Low Light", 238), ("Halogen", 227), ("Radio Edit", 180)]);
    let files = [
        tagged("Low Light", 1, 238),
        tagged("Halogen", 2, 227),
        tagged("Demo 2019", 3, 412),
    ];
    let found = run(&files, &tracks);
    assert_eq!(
        found,
        [
            (Some(0), Method::SameTitle),
            (Some(1), Method::SameTitle),
            (None, Method::None),
        ]
    );
    // "Radio Edit" is a track of Deezer that is not among the files.
    assert!(!found.iter().any(|(t, _)| *t == Some(2)));
}

#[test]
fn the_disc_and_the_number_tell_apart_two_tracks_of_the_same_title() {
    let tracks = [track("Intro", 60, 1, 1), track("Intro", 95, 2, 1)];
    let mut second = tagged("Intro", 1, 95);
    second.disc = 2;
    let files = [second, tagged("Intro", 1, 60)];
    let same = Method::SameTitle;
    assert_eq!(run(&files, &tracks), [(Some(1), same), (Some(0), same)]);
}

#[test]
fn two_files_after_one_track_are_never_matched_silently() {
    let tracks = album(&[("Halogen", 227)]);
    let files = [tagged("Halogen", 1, 227), tagged("Halogen", 2, 227)];
    let found = run(&files, &tracks);
    assert_eq!(
        found,
        [(Some(0), Method::DurationNear), (None, Method::None)]
    );
}

#[test]
fn a_short_title_is_not_looked_for_in_names() {
    let tracks = album(&[("Go", 100), ("Halo Lights", 300), ("Halo", 500)]);
    let files = [
        untagged("go go go.flac", 700),
        untagged("03 halo lights.flac", 900),
    ];
    assert_eq!(
        run(&files, &tracks),
        [(None, Method::None), (Some(1), Method::FileName)]
    );
}

#[test]
fn titles_compare_by_their_words() {
    assert_eq!(normalize("Halogen (feat. Mira Sol)"), "halogen");
    assert_eq!(normalize("  Low-Light [2024 Remaster] "), "low light");
    assert_eq!(normalize("Crème Brûlée!"), "crème brûlée");
    assert_eq!(normalize("(Intro)"), "");
}
