//! Tag-only credits use the existing normalized name. A portable identity can
//! disambiguate homonyms within one album, including its primary track credits.
use crate::{credits::norm, links::Ids, portable::State};
use melodico_core::search;
use serde_json::Value;
use sqlx::SqliteConnection;

pub(crate) async fn bind(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    state: &State,
) -> sqlx::Result<Option<i64>> {
    let profile = &state.visible["artist"];
    let Some(name) = state.visible["album"]["artists"]["value"][0]
        .as_str()
        .or_else(|| profile["name"]["value"].as_str())
        .filter(|s| !s.trim().is_empty())
    else {
        return Ok(None);
    };
    let mbid = profile["musicBrainzArtist"]["value"].as_str().or_else(|| {
        let item = &state.visible["album"];
        let mb = &item["musicBrainzArtists"];
        if mb["source"] == "tags"
            && item["artists"]["value"][0] != state.tags["album"]["artists"]["value"][0]
        {
            None
        } else {
            mb["value"][0].as_str()
        }
    });
    let resolved = resolve(
        db,
        name,
        profile["id"].as_str(),
        mbid,
        profile["deezerId"]["value"].as_i64(),
    )
    .await?;
    if let Some(id) = resolved {
        ids.bind_artist(name, id);
    }
    Ok(resolved)
}

/// Name-only credits keep their own normalized lookup key. An identified
/// artist must never claim all unqualified namesakes because it was read first.
async fn resolve(
    db: &mut SqliteConnection,
    name: &str,
    uuid: Option<&str>,
    mbid: Option<&str>,
    deezer: Option<i64>,
) -> sqlx::Result<Option<i64>> {
    if let Some(uuid) = uuid
        && let Some((id, bound)) = sqlx::query_as::<_, (i64, bool)>(
            "SELECT artist_id,bound FROM artist_profiles WHERE uuid=?",
        )
        .bind(uuid)
        .fetch_optional(&mut *db)
        .await?
    {
        if !bound {
            sqlx::query("UPDATE artist_profiles SET bound=1 WHERE artist_id=?")
                .bind(id)
                .execute(db)
                .await?;
        }
        return Ok(Some(id));
    }
    if uuid.is_none() && mbid.is_none() && deezer.is_none() {
        return Ok(None);
    }
    let existing = sqlx::query_scalar::<_, i64>(
        "SELECT a.id FROM artists a JOIN artist_profiles p ON a.id=p.artist_id
          WHERE (a.mbid=?1 OR a.deezer_artist_id=?2)
          AND (a.mbid IS NULL OR ?1 IS NULL OR a.mbid=?1)
          AND (a.deezer_artist_id IS NULL OR ?2 IS NULL OR a.deezer_artist_id=?2)
          AND (?3 IS NULL OR (NOT p.bound AND NOT p.local)) LIMIT 2",
    )
    .bind(mbid)
    .bind(deezer)
    .bind(uuid)
    .fetch_all(&mut *db)
    .await?;
    let id = if let [id] = existing.as_slice() {
        *id
    } else if !existing.is_empty() && uuid.is_none() {
        // Keep ambiguous external credits separate from both identified
        // artists and ordinary unqualified credits with the same spelling.
        let key = format!("{}\n?{}:{deezer:?}", norm(name), mbid.unwrap_or_default());
        let id = sqlx::query_scalar(
            "INSERT INTO artists(name,sort_name,name_norm) VALUES (?,?,?)
              ON CONFLICT(name_norm) DO UPDATE SET name_norm=excluded.name_norm RETURNING id",
        )
        .bind(name)
        .bind(search::sort_key(name))
        .bind(key)
        .fetch_one(db)
        .await?;
        return Ok(Some(id));
    } else {
        sqlx::query_scalar("INSERT INTO artists(name,sort_name,name_norm) VALUES (?,?,? || char(10) || hex(randomblob(16))) RETURNING id")
            .bind(name).bind(search::sort_key(name)).bind(norm(name)).fetch_one(&mut *db).await?
    };
    if let Some(uuid) = uuid {
        sqlx::query("UPDATE artist_profiles SET uuid=?,bound=1 WHERE artist_id=?")
            .bind(uuid)
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    sqlx::query("UPDATE artists SET mbid=coalesce(?,mbid),deezer_artist_id=coalesce(?,deezer_artist_id) WHERE id=?")
        .bind(mbid).bind(deezer).bind(id).execute(db).await?;
    Ok(Some(id))
}

/// Resolve before clearing the current album override. Reimporting one
/// namesake must not change the provider ID of another namesake.
pub(crate) async fn before_import(
    db: &mut SqliteConnection,
    album: i64,
    ids: &mut Ids,
    artist: Option<&crate::imports::Artist>,
) -> sqlx::Result<()> {
    let Some(artist) = artist else { return Ok(()) };
    let current = sqlx::query_as::<_, (i64, String)>(
        "SELECT r.id,r.name FROM artists r JOIN albums a ON a.album_artist_id=r.id WHERE a.id=?",
    )
    .bind(album)
    .fetch_optional(db)
    .await?;
    if let Some((id, name)) = current
        && norm(&name) == norm(&artist.name)
    {
        ids.bind_artist(&artist.name, id);
    }
    Ok(())
}

pub(crate) fn retain_credit(state: &mut State, previous: &Value) {
    let before = previous["value"][0].as_str().map(norm);
    let after = state.visible["album"]["artists"]["value"][0]
        .as_str()
        .map(norm);
    if before != after {
        if let Some(fields) = state.visible.as_object_mut() {
            fields.remove("artist");
            fields.remove("unassignedArtistPhoto");
        }
        let tags = &state.tags["album"];
        if after == tags["artists"]["value"][0].as_str().map(norm) {
            if let Some(ids) = tags.get("musicBrainzArtists") {
                state.visible["album"]["musicBrainzArtists"] = ids.clone();
            }
        } else if let Some(item) = state.visible["album"].as_object_mut() {
            item.remove("musicBrainzArtists");
        }
    }
}

/// Rebind unambiguous album artist IDs from audio tags even if that album
/// has no document. Only inspect the albums in this batch.
pub(crate) async fn tagged(
    db: &mut SqliteConnection,
    albums: &std::collections::BTreeSet<i64>,
    touched: &mut std::collections::BTreeSet<i64>,
) -> sqlx::Result<()> {
    if albums.is_empty() {
        return Ok(());
    }
    let rows=sqlx::query_as::<_,(i64,i64,String,String)>(
        "SELECT a.id,r.id,r.name,json_extract(t.file_tags,'$.musicbrainz.album_artists[0]') AS mb
         FROM json_each(?) j CROSS JOIN albums a ON a.id=j.value
         CROSS JOIN tracks t ON t.album_id=a.id JOIN artists r ON r.id=a.album_artist_id
         WHERE t.missing_since IS NULL AND mb IS NOT NULL AND mb<>''
           AND json_extract(a.override_values,'$.album_artist_id') IS NULL
         GROUP BY a.id HAVING count(DISTINCT json_extract(t.file_tags,'$.musicbrainz.album_artists[0]'))=1")
         .bind(sqlx::types::Json(albums)).fetch_all(&mut *db).await?;
    for (album, old, name, mbid) in rows {
        let Some(id) = resolve(db, &name, None, Some(&mbid), None).await? else {
            continue;
        };
        if old == id {
            continue;
        }
        sqlx::query("UPDATE albums SET album_artist_id=?1,file_values=json_set(file_values,'$.album_artist_id',?1) WHERE id=?2")
            .bind(id).bind(album).execute(&mut *db).await?;
        sqlx::query(
            "UPDATE track_artists SET artist_id=? WHERE artist_id=? AND role='primary'
           AND track_id IN (SELECT id FROM tracks WHERE album_id=? AND missing_since IS NULL)",
        )
        .bind(id)
        .bind(old)
        .bind(album)
        .execute(&mut *db)
        .await?;
        touched.extend([old, id]);
    }
    Ok(())
}

/// Reproject only ambiguous credits and identifiers present before the first
/// scan with portable profiles. No directory walk or re-decoding is necessary.
pub(crate) async fn rebind(
    db: &melodico_core::db::Db,
    observer: &dyn crate::progress::Observer,
) -> sqlx::Result<()> {
    use crate::{portable, refresh};
    let pending = sqlx::query_scalar("SELECT album_id FROM artist_rebind")
        .fetch_all(db.read())
        .await?;
    for album in pending {
        if observer.cancelled() {
            break;
        }
        let _guard = crate::sync::lock(album).await;
        let mut tx = db.begin_write().await?;
        if let Some(state) = portable::load(&mut tx, album).await? {
            if state.visible["artist"]["id"].is_null()
                && state.issue.is_none()
                && state.conflicts.is_empty()
                && !state.pending
            {
                portable::project(&mut tx, album, &state).await?;
                super::recover::observe(&mut tx, album, &state).await?;
            }
        } else {
            let mut rows = refresh::Touched::default();
            tagged(&mut tx, &[album].into(), &mut rows.artists).await?;
            if !rows.artists.is_empty() {
                refresh::refresh(&mut tx, &mut rows, &mut Ids::default(), &mut Ids::default())
                    .await?;
                search::sync(&mut tx).await?;
            }
        }
        sqlx::query("DELETE FROM artist_rebind WHERE album_id=?")
            .bind(album)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}
