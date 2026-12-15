use serde_json::json;

use super::{Local, album_id, score, similarity};
use crate::deezer::models::{Album, Track};

#[test]
fn ids_and_links_name_an_album() {
    assert_eq!(album_id("302127"), Some(302_127));
    assert_eq!(album_id(" 302127 "), Some(302_127));
    assert_eq!(
        album_id("https://www.deezer.com/album/302127"),
        Some(302_127)
    );
    assert_eq!(
        album_id("https://www.deezer.com/it/album/302127"),
        Some(302_127)
    );
    assert_eq!(
        album_id("http://deezer.com/en/album/302127?utm_source=x#top"),
        Some(302_127)
    );
    assert_eq!(album_id("www.deezer.com/album/302127/"), Some(302_127));
    assert_eq!(album_id("deezer.com/album/302127"), Some(302_127));
}

#[test]
fn other_words_and_links_name_no_album() {
    for query in [
        "",
        "Daft Punk",
        "1999 Prince",
        "https://www.deezer.com/artist/27",
        "https://www.deezer.com/it/track/302127",
        "https://www.deezer.com/album/abc",
        "https://example.com/album/302127",
        "https://deezer.com.example.com/album/302127",
        "https://www.deezer.com/italia/album/302127",
        "99999999999999999999999",
    ] {
        assert_eq!(album_id(query), None, "{query}");
    }
}

#[test]
fn similarity_ignores_case_spaces_and_punctuation() {
    assert!((similarity("Neon Tide", "neon-tide!") - 1.0).abs() < f64::EPSILON);
    assert!(
        similarity("Neon Tide", "Neon Tide (Live)")
            > similarity("Neon Tide", "Neon Tide (Deluxe Edition)")
    );
    assert!(similarity("Neon Tide", "Neon Tides") > 0.8);
    assert!(similarity("Neon Tide", "Paper Boats") < 0.2);
    assert!(similarity("", "Neon Tide").abs() < f64::EPSILON);
}

fn album(title: &str, artist: &str) -> Album {
    serde_json::from_value(json!({
        "id": 1, "title": title, "release_date": "2024-03-15", "label": "Tidewater",
        "record_type": "album", "artist": {"id": 2, "name": artist},
        "cover_xl": "https://cdn.example/1.jpg", "nb_tracks": 0
    }))
    .unwrap()
}

fn tracks(durations: &[u32]) -> Vec<Track> {
    durations
        .iter()
        .enumerate()
        .map(|(i, d)| {
            serde_json::from_value(json!({
                "id": i, "title": format!("T{i}"), "duration": d, "track_position": i + 1,
                "disk_number": 1, "isrc": null, "artist": {"id": 2, "name": "Halcyon Drive"}
            }))
            .unwrap()
        })
        .collect()
}

const NEON: [u32; 4] = [238, 261, 252, 227];

fn local() -> Local {
    Local {
        title: "Neon Tide".into(),
        artist: Some("Halcyon Drive".into()),
        durations: NEON.to_vec(),
    }
}

#[test]
fn the_same_album_scores_100() {
    let found = score(
        &local(),
        &album("Neon Tide", "Halcyon Drive"),
        &tracks(&NEON),
    );
    assert_eq!(found.score, 100);
    assert_eq!(
        (found.track_count, found.duration, found.same_durations),
        (4, 978, 4)
    );
    assert_eq!(found.record_type.as_deref(), Some("album"));
    assert!(found.has_cover);
}

#[test]
fn other_editions_score_less() {
    let same = score(
        &local(),
        &album("Neon Tide", "Halcyon Drive"),
        &tracks(&NEON),
    )
    .score;
    let deluxe = [&NEON[..], &[251, 252, 298]].concat();
    let deluxe = score(
        &local(),
        &album("Neon Tide (Deluxe Edition)", "Halcyon Drive"),
        &tracks(&deluxe),
    );
    let live = score(
        &local(),
        &album("Neon Tide (Live)", "Halcyon Drive"),
        &tracks(&[270, 290, 280, 249]),
    );
    let other = score(
        &local(),
        &album("Neon Tides", "The Low Coast"),
        &tracks(&[201, 233, 188]),
    );
    assert!(
        same > deluxe.score && deluxe.score > live.score,
        "{same} {} {}",
        deluxe.score,
        live.score
    );
    assert!(other.score < live.score, "{}", other.score);
    assert_eq!(deluxe.same_durations, 4);
    assert_eq!(live.same_durations, 0);
}

#[test]
fn the_total_duration_counts() {
    // The four tracks of the files and one more: the album closer to their length scores more.
    let long = score(
        &local(),
        &album("Neon Tide", "Halcyon Drive"),
        &tracks(&[238, 261, 252, 227, 1200]),
    );
    let short = score(
        &local(),
        &album("Neon Tide", "Halcyon Drive"),
        &tracks(&[238, 261, 252, 227, 30]),
    );
    assert_eq!((long.same_durations, short.same_durations), (4, 4));
    assert!(long.score < short.score, "{} {}", long.score, short.score);
}

#[test]
fn without_an_artist_the_title_counts_alone() {
    let local = Local {
        artist: None,
        ..local()
    };
    let found = score(&local, &album("Neon Tide", "Halcyon Drive"), &tracks(&NEON));
    assert_eq!(found.score, 100);
}

#[test]
fn an_empty_album_scores_without_dividing_by_zero() {
    let local = Local::default();
    let found = score(&local, &album("Neon Tide", "Halcyon Drive"), &[]);
    assert_eq!(
        found.score, 30,
        "no title, no files; the same count and length"
    );
}
