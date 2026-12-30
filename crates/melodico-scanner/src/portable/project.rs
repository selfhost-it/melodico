//! Build the shared REST and Subsonic index from the selected fields. Keep the original
//! tags intact. Artist and genre ids always come from the receiving server.

use super::State;
use crate::credits::norm;
use crate::links::{self, Ids};
use crate::refresh::{self, Touched};
use melodico_core::search;
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use std::collections::HashSet;

fn names(component: &Value, key: &str, seen: &mut HashSet<String>) -> Vec<String> {
    component[key]["value"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && seen.insert(norm(s)))
        .map(str::to_owned)
        .collect()
}

fn overrides(item: &Value, tags: &Value) -> Value {
    let mut own = json!({});
    if item["title"] != tags["title"]
        && let Some(title) = item["title"]["value"].as_str()
    {
        own["title"] = json!(title);
        own["sort_title"] = json!(search::sort_key(title));
    }
    for (key, col) in [
        ("year", "year"),
        ("disc", "disc_no"),
        ("number", "track_no"),
        ("compilation", "compilation"),
        ("releaseDate", "release_date"),
        ("label", "label"),
    ] {
        if item[key] != tags[key] && !item[key].is_null() {
            own[col] = item[key]["value"].clone();
        }
    }
    own
}

struct Projection {
    artists: Ids,
    main: Option<i64>,
    genres: Ids,
    touched: Touched,
}

impl Projection {
    async fn track(
        &mut self,
        db: &mut SqliteConnection,
        id: i64,
        item: &Value,
        tags: &Value,
    ) -> sqlx::Result<()> {
        let mut own = overrides(item, tags);
        let mut seen = HashSet::new();
        let primary = names(item, "artists", &mut seen);
        let guests = names(item, "guests", &mut seen);
        if item["artists"] != tags["artists"] || item["guests"] != tags["guests"] {
            own["artists"] = json!(primary.iter().chain(&guests).collect::<Vec<_>>());
        }
        let genres = names(item, "genres", &mut HashSet::new());
        if item["genres"] != tags["genres"] {
            own["genres"] = json!(genres);
        }
        for (key, col) in [
            ("trackGain", "track_gain"),
            ("trackPeak", "track_peak"),
            ("albumGain", "album_gain"),
            ("albumPeak", "album_peak"),
        ] {
            if item[key] != tags[key]
                && let Some(gain) = item[key]["value"].as_f64()
            {
                own["replay_gain"][col] = json!(gain);
            }
        }
        let title = item["title"]["value"].as_str().unwrap_or_default();
        let sort = search::sort_key(title);
        let year = item["year"]["value"].as_i64();
        let disc = item["disc"]["value"].as_i64();
        let number = item["number"]["value"].as_i64();
        let deezer = item["deezerId"]["value"].as_i64();
        let encoded = own.to_string();
        sqlx::query!(
            "UPDATE tracks SET title = ?, sort_title = ?, year = ?, disc_no = ?, track_no = ?,
             deezer_track_id = ?, override_values = ?, updated_at = unixepoch() WHERE id = ?",
            title,
            sort,
            year,
            disc,
            number,
            deezer,
            encoded,
            id
        )
        .execute(&mut *db)
        .await?;
        links::set_credits(
            db,
            &mut self.artists,
            id,
            false,
            &primary,
            &guests,
            &mut self.touched.artists,
        )
        .await?;
        links::set_genres(
            db,
            &mut self.genres,
            id,
            false,
            &genres,
            &mut self.touched.genres,
        )
        .await
    }

    async fn album(
        &mut self,
        db: &mut SqliteConnection,
        id: i64,
        state: &State,
    ) -> sqlx::Result<()> {
        let item = &state.visible["album"];
        let tags = &state.tags["album"];
        let mut own = overrides(item, tags);
        if let Some(artist) = self.main {
            own["album_artist_id"] = json!(artist);
            self.touched.artists.insert(artist);
        } else if item["artists"] != tags["artists"]
            && let Some(name) = names(item, "artists", &mut HashSet::new()).first()
        {
            let artist = links::artist(db, &mut self.artists, name).await?;
            own["album_artist_id"] = json!(artist);
            self.touched.artists.insert(artist);
        }
        if item["genres"] != tags["genres"] {
            let mut ids = Vec::new();
            for name in names(item, "genres", &mut HashSet::new()) {
                ids.push(links::genre(db, &mut self.genres, &name).await?);
            }
            if let Some(first) = ids.first() {
                own["genre_primary_id"] = json!(first);
            }
            self.touched.genres.extend(&ids);
            own["genres"] = json!(ids);
        }
        let deezer = item["deezerId"]["value"].as_i64();
        let label = item["label"]["value"].as_str();
        // The catalog exposes a year-only tag through year, leaving release_date
        // unset. Keep explicit dates (including imported years) as supplied.
        let release = item["releaseDate"]["value"]
            .as_str()
            .filter(|text| text.len() != 4 || item["releaseDate"]["source"] != "tags");
        let encoded = own.to_string();
        // Cover storage is independent of portable metadata.
        sqlx::query!(
            "UPDATE albums SET override_values = json_patch(json_remove(override_values,
                  '$.title','$.sort_title','$.year','$.label','$.release_date','$.album_artist_id',
                  '$.genre_primary_id','$.genres','$.compilation'), ?),
               label = ?, release_date = ?, deezer_album_id = ? WHERE id = ?",
            encoded,
            label,
            release,
            deezer,
            id
        )
        .execute(&mut *db)
        .await?;
        self.touched.albums.insert(id);
        Ok(())
    }
}

/// Update metadata columns, relationships, aggregates and search in one transaction.
/// This does not save `state` or write files.
pub async fn project(db: &mut SqliteConnection, album: i64, state: &State) -> sqlx::Result<()> {
    apply(db, album, state, false).await
}

pub(super) async fn apply(
    db: &mut SqliteConnection,
    album: i64,
    state: &State,
    unedited_tracks: bool,
) -> sqlx::Result<()> {
    let mut artists = Ids::default();
    let main = crate::artists::identity::bind(db, &mut artists, state).await?;
    let mut projection = Projection {
        artists,
        main,
        genres: Ids::default(),
        touched: Touched::default(),
    };
    // On first import the scanner already indexed the tags. A newly
    // identified or renamed artist may still disambiguate a track credit.
    let reuse = unedited_tracks
        && main.is_none()
        && state.tags["album"]["musicBrainzArtists"].is_null()
        && state.visible["album"]["artists"] == state.tags["album"]["artists"]
        && state.visible["tracks"] == state.tags["tracks"];
    for (i, id) in state.ids.iter().enumerate() {
        if reuse || state.missing.contains(id) {
            continue;
        }
        projection
            .track(
                db,
                *id,
                &state.visible["tracks"][i],
                &state.tags["tracks"][i],
            )
            .await?;
    }
    projection.album(db, album, state).await?;
    refresh::refresh(
        db,
        &mut projection.touched,
        &mut projection.artists,
        &mut projection.genres,
    )
    .await?;
    search::sync(db).await
}
