use lofty::prelude::*;
use lofty::tag::{ItemValue, Tag, TagItem, TagType};

use super::{VALUE_MAX, VALUES_MAX, guarded, normalize, numbers, year};

#[test]
fn a_reader_that_panics_is_an_error() {
    let failed: Result<(), String> = guarded(|| panic!("a malformed atom"));
    assert!(failed.is_err());
    assert_eq!(guarded(|| Ok(3)), Ok(3));
}

#[test]
fn numbers_come_alone_with_a_total_or_as_n_of_m() {
    assert_eq!(numbers(Some("3"), Some("12")), (Some(3), Some(12)));
    assert_eq!(numbers(Some("1/2"), None), (Some(1), Some(2)));
    assert_eq!(numbers(Some(" 1 / 2 "), Some("3")), (Some(1), Some(3)));
    assert_eq!(numbers(Some("4"), None), (Some(4), None));
    assert_eq!(numbers(Some("0"), Some("0")), (None, None));
    assert_eq!(numbers(Some("A1"), None), (None, None));
    assert_eq!(numbers(None, Some("9")), (None, Some(9)));
}

#[test]
fn the_year_is_the_start_of_the_date() {
    assert_eq!(year("2021"), Some(2021));
    assert_eq!(year("2021-03-05"), Some(2021));
    assert_eq!(year("2021-03-05T10:00:00"), Some(2021));
    assert_eq!(year("0000"), None);
    assert_eq!(year("21"), None);
    assert_eq!(year("anno 2021"), None);
}

#[test]
fn huge_or_many_values_of_a_tag_are_cut() {
    let mut tag = Tag::new(TagType::VorbisComments);
    let huge = format!("a{}", "è;".repeat(4096));
    tag.push(TagItem::new(
        ItemKey::TrackTitle,
        ItemValue::Text(huge.clone()),
    ));
    for n in 0..1000 {
        tag.push(TagItem::new(
            ItemKey::TrackArtist,
            ItemValue::Text(format!("{n} {huge}")),
        ));
    }
    let tags = normalize(&tag);
    let title = tags.title.unwrap();
    assert!(
        title.len() <= VALUE_MAX && huge.starts_with(&title),
        "{}",
        title.len()
    );
    assert_eq!(tags.artists.len(), VALUES_MAX);
    assert!(tags.artists.iter().all(|a| a.len() <= VALUE_MAX));
    assert!(tags.artists[1].starts_with("1 aè;"));
}

#[test]
fn replay_gain_falls_back_to_r128_independently_for_track_and_album() {
    let mut tag = Tag::new(TagType::VorbisComments);
    let empty = normalize(&tag);
    assert!(empty.replay_gain.is_empty());
    assert!(
        serde_json::to_value(empty)
            .unwrap()
            .get("replay_gain")
            .is_none()
    );

    tag.insert_text(ItemKey::R128TrackGain, "-2304".into());
    tag.insert_text(ItemKey::R128AlbumGain, "-1536".into());
    let values = normalize(&tag).replay_gain;
    assert_eq!(values.track_gain, Some(-4.0));
    assert_eq!(values.album_gain, Some(-1.0));
    assert_eq!(values.track_peak, None);
    assert_eq!(values.album_peak, None);

    tag.insert_text(ItemKey::ReplayGainTrackGain, "-6 dB".into());
    tag.insert_text(ItemKey::ReplayGainTrackPeak, "0.95".into());
    tag.insert_text(ItemKey::ReplayGainAlbumGain, "NaN".into());
    tag.insert_text(ItemKey::ReplayGainAlbumPeak, "-1".into());
    assert_eq!(
        serde_json::to_value(normalize(&tag)).unwrap()["replay_gain"],
        serde_json::json!({"track_gain": -6.0, "track_peak": 0.95, "album_gain": -1.0})
    );
    tag.insert_text(ItemKey::ReplayGainAlbumGain, "-2.5 dB".into());
    assert_eq!(normalize(&tag).replay_gain.album_gain, Some(-2.5));
}
