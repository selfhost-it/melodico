//! Translate only the supported fields into the portable vocabulary. Track ids remain private.
//! Rebuild names from the original tags even when the displayed links are imported.

use serde_json::{Value, json};
use sqlx::SqliteConnection;

use super::State;
use crate::{folders, genres, imports, summary, write::dir_of};

fn set(target: &mut Value, key: &str, value: &Value, source: &str) {
    if !value.is_null() && value != "" && !value.as_array().is_some_and(Vec::is_empty) {
        target[key] = json!({"value": value, "source": source});
    }
}

fn tag(target: &mut Value, key: &str, value: &Value) {
    set(target, key, value, "tags");
}

fn imported(target: &mut Value, key: &str, value: &Value) {
    set(target, key, value, "deezer");
}

fn date(tags: &Value) -> Value {
    // Dates in the audio may include times, or consist only of a year.
    let Some(text) = tags["date"].as_str() else {
        return Value::Null;
    };
    let date = text.get(..10).unwrap_or(text);
    if date.len() == 4 && date.bytes().all(|d| d.is_ascii_digit()) {
        return json!(date);
    }
    let sample = json!({"format":"melodico","schemaVersion":2,"type":"album",
        "album":{"releaseDate":{"value":date,"source":"tags"}}});
    if melodico_core::collection::validate_album(&sample).is_ok() {
        json!(date)
    } else {
        tags["year"]
            .as_u64()
            .map_or(Value::Null, |y| json!(format!("{y:04}")))
    }
}

fn track_tags(tags: &Value, path: &str) -> Value {
    let c = imports::file_credits(tags, path);
    let mut out = json!({"path":path});
    tag(&mut out, "title", &json!(c.title));
    if let Some(main) = c.main {
        tag(&mut out, "artists", &json!([main]));
    }
    tag(&mut out, "guests", &json!(c.guests));
    let names = serde_json::from_value::<Vec<String>>(tags["genres"].clone()).unwrap_or_default();
    tag(&mut out, "genres", &json!(genres::split(&names)));
    let disc = tags["disc"]
        .as_u64()
        .or_else(|| folders::disc_of(dir_of(path)).map(u64::from));
    tag(&mut out, "disc", &json!(disc));
    tag(&mut out, "releaseDate", &date(tags));
    for (name, key) in [
        ("year", "/year"),
        ("number", "/track"),
        ("totalTracks", "/track_total"),
        ("isrc", "/isrc"),
        ("musicBrainzArtists", "/musicbrainz/artists"),
        ("musicBrainzTrack", "/musicbrainz/track"),
        ("musicBrainzRecording", "/musicbrainz/recording"),
        ("trackGain", "/replay_gain/track_gain"),
        ("trackPeak", "/replay_gain/track_peak"),
        ("albumGain", "/replay_gain/album_gain"),
        ("albumPeak", "/replay_gain/album_peak"),
    ] {
        if let Some(v) = tags.pointer(key) {
            tag(&mut out, name, v);
        }
    }
    out
}

fn track_import(own: &Value, deezer: Option<i64>) -> Value {
    let mut out = json!({});
    for (key, col) in [
        ("title", "title"),
        ("year", "year"),
        ("disc", "disc_no"),
        ("number", "track_no"),
    ] {
        imported(&mut out, key, &own[col]);
    }
    if let Some((main, guests)) = own["artists"].as_array().and_then(|v| v.split_first()) {
        imported(&mut out, "artists", &json!([main]));
        imported(&mut out, "guests", &json!(guests));
    }
    imported(&mut out, "deezerId", &json!(deezer));
    out
}

fn album_tags(file: &Value, artist: Option<String>, tags: &[Value], tracks: &[Value]) -> Value {
    let mut album = json!({});
    tag(&mut album, "title", &file["title"]);
    tag(&mut album, "year", &file["year"]);
    if let Some(artist) = artist {
        tag(&mut album, "artists", &json!([artist]));
    }
    let compilation = tags.iter().any(|t| t["compilation"] == true);
    tag(&mut album, "compilation", &json!(compilation));
    for (name, path) in [
        ("label", "/label"),
        ("upc", "/barcode"),
        ("totalDiscs", "/disc_total"),
        ("musicBrainzRelease", "/musicbrainz/release"),
        ("musicBrainzReleaseGroup", "/musicbrainz/release_group"),
        ("musicBrainzArtists", "/musicbrainz/album_artists"),
    ] {
        if let Some(value) = summary::most_frequent(tags.iter().filter_map(|t| t.pointer(path))) {
            tag(&mut album, name, value);
        }
    }
    let dates = tracks.iter().filter_map(|t| t["releaseDate"].get("value"));
    if let Some(value) = summary::most_frequent(dates) {
        tag(&mut album, "releaseDate", value);
    }
    let mut names = Vec::new();
    if let Some(main) =
        summary::most_frequent(tracks.iter().filter_map(|t| t["genres"]["value"].get(0)))
    {
        names.push(main.clone());
    }
    for name in tracks
        .iter()
        .filter_map(|t| t["genres"]["value"].as_array())
        .flatten()
    {
        if names.len() < 256 && !names.contains(name) {
            names.push(name.clone());
        }
    }
    tag(&mut album, "genres", &json!(names));
    album
}

async fn album_import(
    db: &mut SqliteConnection,
    own: &Value,
    deezer: Option<i64>,
) -> sqlx::Result<Value> {
    let mut out = json!({});
    for (name, key) in [
        ("title", "title"),
        ("year", "year"),
        ("label", "label"),
        ("releaseDate", "release_date"),
    ] {
        imported(&mut out, name, &own[key]);
    }
    imported(&mut out, "deezerId", &json!(deezer));
    if let Some(id) = own["album_artist_id"].as_i64()
        && let Some(name) = sqlx::query_scalar!("SELECT name FROM artists WHERE id = ?", id)
            .fetch_optional(&mut *db)
            .await?
    {
        imported(&mut out, "artists", &json!([name]));
    }
    if let Some(array) = own["genres"].as_array() {
        let ids = json!(array).to_string();
        let names = sqlx::query_scalar!(
            r#"SELECT g.name AS "name!" FROM json_each(?) j JOIN genres g ON g.id = j.value ORDER BY j.key"#, ids
        ).fetch_all(&mut *db).await?;
        imported(&mut out, "genres", &json!(names));
    }
    Ok(out)
}

pub(super) fn overlay(dst: &mut Value, source: &Value) {
    if let Some(values) = source.as_object() {
        for (key, value) in values {
            dst[key] = value.clone();
        }
    }
}

/// Read the underlying tags and current overrides directly. Call this after a legacy
/// import to identify the accepted fields. Use `current` to retain portable provenance.
pub async fn catalog(db: &mut SqliteConnection, album: i64) -> sqlx::Result<State> {
    snapshot(db, album).await.map(|(state, _)| state)
}

/// Check the raw columns before translating the legacy import fields. An
/// override such as `ReplayGain` can survive a move without a legacy import.
pub(super) async fn snapshot(db: &mut SqliteConnection, album: i64) -> sqlx::Result<(State, bool)> {
    let source = sqlx::query!(
        r#"SELECT f.path, a.file_values, a.override_values, a.deezer_album_id,
                  ar.name AS "artist?: String"
           FROM albums a JOIN folders f ON a.folder_id = f.id
           LEFT JOIN artists ar ON ar.id = json_extract(a.file_values,'$.album_artist_id')
           WHERE a.id = ?"#,
        album
    )
    .fetch_one(&mut *db)
    .await?;
    let rows = sqlx::query!(
        r#"SELECT id AS "id!", path, fingerprint, duration_ms, file_tags, override_values,
                  deezer_track_id, missing_since
           FROM tracks WHERE album_id = ?
           ORDER BY missing_since IS NOT NULL, json_extract(file_tags,'$.disc'),
                    json_extract(file_tags,'$.track'), path"#,
        album
    )
    .fetch_all(&mut *db)
    .await?;
    let unedited = rows
        .iter()
        .all(|row| row.override_values == "{}" && row.deezer_track_id.is_none());
    let mut ids = Vec::new();
    let mut missing = std::collections::BTreeSet::new();
    let mut originals = Vec::new();
    let mut tracks = Vec::new();
    let mut imports = Vec::new();
    for row in rows {
        if row.missing_since.is_some() {
            missing.insert(row.id);
        }
        let relative = row
            .path
            .strip_prefix(&source.path)
            .unwrap_or(&row.path)
            .trim_start_matches('/');
        let raw: Value = serde_json::from_str(&row.file_tags).unwrap_or_default();
        let mut track = track_tags(&raw, relative);
        track["fingerprint"] = json!(row.fingerprint);
        track["durationMs"] = json!(row.duration_ms);
        let own: Value = serde_json::from_str(&row.override_values).unwrap_or_default();
        imports.push(track_import(&own, row.deezer_track_id));
        tracks.push(track);
        originals.push(raw);
        ids.push(row.id);
    }
    let file: Value = serde_json::from_str(&source.file_values).unwrap_or_default();
    let own: Value = serde_json::from_str(&source.override_values).unwrap_or_default();
    // Keep unavailable rows in the document until cleanup, outside album summaries.
    let present = tracks.len() - missing.len();
    let track_albums = originals
        .iter()
        .map(|t| t["album"].as_str().map(str::to_owned))
        .collect();
    let track_releases = originals
        .iter()
        .map(|t| {
            t["musicbrainz"]["release"]
                .as_str()
                .map(crate::identity::normalize)
        })
        .collect();
    let originals = &originals[..present];
    let raw = album_tags(&file, source.artist, originals, &tracks[..present]);
    let imported = album_import(db, &own, source.deezer_album_id).await?;
    let fallback = json!({"album":imported,"tracks":imports});
    let tags =
        json!({"format":"melodico","type":"album","schemaVersion":2,"album":raw,"tracks":tracks});
    let mut visible = tags.clone();
    overlay(&mut visible["album"], &imported);
    for (i, own) in imports.iter().enumerate() {
        overlay(&mut visible["tracks"][i], own);
    }
    let local = json!({"album":{},"tracks":vec![json!({});ids.len()]});
    let state = State {
        visible,
        local,
        tags,
        fallback,
        ids,
        track_releases,
        missing,
        track_albums,
        ..State::default()
    };
    Ok((state, unedited))
}
