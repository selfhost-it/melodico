use serde_json::{Value, json};

use super::{Accent, Column, CoverSize, Prefs, load, parse, save};
use crate::db::testing::temp_db;
use crate::users::{self, NewUser};

fn from(value: Value) -> Result<Prefs, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[test]
fn missing_keys_take_the_defaults() {
    let prefs = from(json!({})).unwrap();
    assert_eq!(prefs, Prefs::default());
    assert_eq!(
        serde_json::to_value(&prefs).unwrap(),
        json!({
            "accent": "#C6F432",
            "cover_size": "medium",
            "album_view": "grid",
            "album_favorites_first": false,
            "artist_view": "grid",
            "book_view": "grid",
            "tracks_columns": ["album", "rating", "plays", "duration", "quality"],
            "language": "auto",
            "nav_collapsed": false,
            "ambient": true,
            "stream_quality": "original",
            "replay_gain": "album",
            "gapless": true,
            "crossfade": 0,
            "listening_stats": true,
            "listening_stats_off_at": null,
            "book_speed": 1.0,
            "book_skip_back": 15,
            "book_skip_forward": 30,
            "book_auto_finish": true,
        })
    );
    let some = from(json!({ "accent": "#FF6A3D", "cover_size": "large" })).unwrap();
    assert_eq!(some.accent, Accent::Orange);
    assert_eq!(some.cover_size, CoverSize::Large);
    assert!(some.ambient);
}

#[test]
fn every_known_value_round_trips() {
    let all = json!({
        "accent": "#2FD3C6",
        "cover_size": "small",
        "album_view": "list",
        "album_favorites_first": true,
        "artist_view": "list",
        "book_view": "list",
        "tracks_columns": ["quality", "album", "rating", "plays", "last_played", "genre", "year",
                           "added", "duration"],
        "language": "en",
        "nav_collapsed": true,
        "ambient": false,
        "stream_quality": "320",
        "replay_gain": "track",
        "gapless": false,
        "crossfade": 6,
        "listening_stats": true,
        "listening_stats_off_at": null,
        "book_speed": 1.2,
        "book_skip_back": 30,
        "book_skip_forward": 60,
        "book_auto_finish": false,
    });
    let prefs = from(all.clone()).unwrap();
    assert_eq!(prefs.tracks_columns.as_slice()[0], Column::Quality);
    assert_eq!(serde_json::to_value(&prefs).unwrap(), all);
    assert!(
        from(json!({ "tracks_columns": [] })).is_ok(),
        "every column hidden"
    );
}

#[test]
fn unknown_keys_and_values_are_refused() {
    for bad in [
        json!({ "volume": 0.8 }),
        json!({ "accent": "#c6f432" }),
        json!({ "accent": "#FFFFFF" }),
        json!({ "accent": null }),
        json!({ "cover_size": "huge" }),
        json!({ "album_view": "table" }),
        json!({ "artist_view": "table" }),
        json!({ "book_view": "table" }),
        json!({ "tracks_columns": ["album", "bitrate"] }),
        json!({ "tracks_columns": "album" }),
        json!({ "language": "fr" }),
        json!({ "nav_collapsed": "yes" }),
        json!({ "ambient": 1 }),
    ] {
        assert!(from(bad.clone()).is_err(), "{bad}");
    }
    let twice = from(json!({ "tracks_columns": ["album", "year", "album"] })).unwrap_err();
    assert!(twice.contains("twice"), "{twice}");
}

#[test]
fn stored_preferences_the_schema_refuses_give_the_defaults() {
    assert_eq!(parse(r##"{"accent": "#000000"}"##, 1), Prefs::default());
}

#[tokio::test]
async fn preferences_are_stored_per_user() {
    let (_dir, db) = temp_db().await;
    let new = |username| NewUser {
        username,
        display_name: username,
        role: "user",
        password_hash: None,
    };
    let giulia = users::create(&db, new("giulia")).await.unwrap();
    let marco = users::create(&db, new("marco")).await.unwrap();
    assert_eq!(load(&db, giulia).await.unwrap(), Some(Prefs::default()));

    let mine = from(json!({ "accent": "#8C9BFF", "nav_collapsed": true })).unwrap();
    assert_eq!(
        save(&db, giulia, mine.clone()).await.unwrap(),
        Some(mine.clone())
    );
    assert_eq!(load(&db, giulia).await.unwrap(), Some(mine));
    assert_eq!(load(&db, marco).await.unwrap(), Some(Prefs::default()));

    assert_eq!(save(&db, 999, Prefs::default()).await.unwrap(), None);
    assert_eq!(load(&db, 999).await.unwrap(), None);
}
