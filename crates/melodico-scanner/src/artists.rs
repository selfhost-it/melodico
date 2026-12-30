//! Shared artist profiles. The queue belongs to the confirmed edit, never to a scan
//! or format upgrade. Each publication uses the guard and original hash of its album.
pub(crate) mod identity;
pub mod portraits;
pub(crate) mod recover;

use crate::{portable, sync};
use melodico_core::{
    db::Db,
    settings::storage::{Category, Destination},
};
use serde_json::{Value, json};
use sqlx::{SqliteConnection, types::Json};
use std::path::Path;

#[derive(sqlx::FromRow)]
struct Artist {
    uuid: String,
    name: String,
    deezer_artist_id: Option<i64>,
    mbid: Option<String>,
    profile: Option<Json<Value>>,
    created: String,
}

impl Artist {
    fn document(&self) -> Value {
        let mut profile = self
            .profile
            .as_deref()
            .cloned()
            .unwrap_or_else(|| json!({}));
        profile["id"] = json!(self.uuid);
        if profile["name"].is_null() {
            profile["name"] = json!({"value":self.name,"source":"tags"});
        }
        if profile["musicBrainzArtist"].is_null()
            && let Some(mbid) = &self.mbid
        {
            profile["musicBrainzArtist"] = json!({"value":mbid,"source":"tags"});
        }
        if self.profile.is_none() {
            profile["updatedAt"] = json!(self.created);
            if let Some(id) = self.deezer_artist_id {
                profile["deezerId"] = json!({"value":id,"source":"deezer"});
            }
        }
        profile
    }
}

async fn get(db: &mut SqliteConnection, id: i64) -> sqlx::Result<Artist> {
    sqlx::query_as(
        "SELECT uuid,profile,name,deezer_artist_id,mbid,
            strftime('%Y-%m-%dT%H:%M:%SZ',created_at,'unixepoch') AS created
         FROM artists a JOIN artist_profiles p ON a.id=p.artist_id WHERE id=?",
    )
    .bind(id)
    .fetch_one(db)
    .await
}

pub async fn main_artist(db: &mut SqliteConnection, album: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT album_artist_id FROM albums WHERE id=?")
        .bind(album)
        .fetch_one(db)
        .await
}

async fn disputed(db: &mut SqliteConnection, album: i64, id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM artist_copies WHERE album_id=? AND artist_id=? AND profile_conflict)")
        .bind(album).bind(id).fetch_one(db).await
}

/// A new album document is self-contained. Retain the album-specific photo
/// reference and avoid assigning a profile to a different album credit.
pub(crate) async fn include(
    db: &mut SqliteConnection,
    album: i64,
    state: &mut portable::State,
) -> sqlx::Result<()> {
    if let Some(id) = main_artist(db, album).await? {
        // The album's profile remains authoritative for this copy until
        // discordant versions are resolved. An image choice resolves no text.
        if disputed(db, album, id).await? {
            return Ok(());
        }
        if let Some(hash) =
            sqlx::query_scalar::<_, String>("SELECT hash FROM previous_portraits WHERE album_id=?")
                .bind(album)
                .fetch_optional(&mut *db)
                .await?
        {
            state.visible["unassignedArtistPhoto"] = json!(hash);
        }
        let artist = get(db, id).await?;
        let mut profile = artist.document();
        let item = &state.visible["album"];
        if artist.profile.is_none() {
            if let Some(name) = item["artists"]["value"].get(0) {
                profile["name"] = json!({"value":name,"source":item["artists"]["source"]});
            }
            if let Some(mbid) = item["musicBrainzArtists"]["value"].get(0)
                && item["artists"]["source"] == item["musicBrainzArtists"]["source"]
            {
                profile["musicBrainzArtist"] =
                    json!({"value":mbid,"source":item["musicBrainzArtists"]["source"]});
            }
        }
        attach(state, profile);
    }
    Ok(())
}

fn attach(state: &mut portable::State, mut profile: Value) {
    if let Some(photo) = state.visible["artist"].get("photo")
        && (state.visible["artist"]["id"].is_null()
            || state.visible["artist"]["id"] == profile["id"])
    {
        profile["photo"] = photo.clone();
    }
    state.visible["artist"] = profile;
}

/// Called in the same transaction as a provider choice. Repeating an unchanged
/// selection must retain its date and must not start another fan-out.
pub async fn confirm(db: &mut SqliteConnection, id: i64, stamp: &str) -> sqlx::Result<()> {
    confirmed(db, id, stamp, None).await
}

async fn confirmed(
    db: &mut SqliteConnection,
    id: i64,
    stamp: &str,
    credit: Option<&Value>,
) -> sqlx::Result<()> {
    let artist = get(db, id).await?;
    let Some(deezer) = artist.deezer_artist_id else {
        return Ok(());
    };
    let mut profile = artist.document();
    if artist.profile.is_some() && profile["deezerId"]["value"] == deezer {
        return Ok(());
    }
    if artist.profile.is_none()
        && let Some(credit) = credit
        && let Some(name) = credit["value"].get(0)
    {
        profile["name"] = json!({"value":name,"source":credit["source"]});
    }
    profile["deezerId"] = json!({"value":deezer,"source":"deezer"});
    profile["updatedAt"] = json!(stamp);
    save_profile(db, id, &profile).await
}

async fn save_profile(db: &mut SqliteConnection, id: i64, profile: &Value) -> sqlx::Result<()> {
    sqlx::query("UPDATE artist_profiles SET profile=?,local=1 WHERE artist_id=?")
        .bind(Json(&profile))
        .bind(id)
        .execute(&mut *db)
        .await?;
    if Category::MusicMetadata.read(db).await? == Destination::Album {
        sqlx::query(
            "INSERT INTO artist_updates(album_id,artist_id,metadata)
          SELECT id,album_artist_id,1 FROM albums WHERE album_artist_id=? AND track_count>0
          ON CONFLICT(album_id) DO UPDATE SET artist_id=excluded.artist_id,metadata=1",
        )
        .bind(id)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

pub(crate) async fn imported(
    db: &mut SqliteConnection,
    album: i64,
    state: &mut portable::State,
    stamp: &str,
    import: Option<&crate::imports::Import>,
) -> sqlx::Result<()> {
    let Some(id) = main_artist(db, album).await? else {
        return Ok(());
    };
    sqlx::query("DELETE FROM artist_updates WHERE album_id=? AND artist_id<>?")
        .bind(album)
        .bind(id)
        .execute(&mut *db)
        .await?;
    if import.is_some_and(|request| request.artist.is_some()) {
        confirmed(db, id, stamp, Some(&state.visible["album"]["artists"])).await?;
    }
    if import.is_some() {
        portraits::available(db, album, id).await?;
    }
    include(db, album, state).await?;
    state.patch = crate::portable::Patch::Full;
    // The full album publication already includes this version.
    sqlx::query("DELETE FROM artist_updates WHERE album_id=? AND NOT portrait")
        .bind(album)
        .execute(db)
        .await?;
    Ok(())
}

async fn prepare(db: &Db, album: i64) -> sqlx::Result<bool> {
    let mut tx = db.begin_write().await?;
    let row=sqlx::query_scalar::<_,i64>(
        "SELECT u.artist_id FROM artist_updates u JOIN albums a ON a.id=u.album_id
            AND a.album_artist_id=u.artist_id WHERE u.album_id=? AND u.metadata AND a.track_count>0")
        .bind(album).fetch_optional(&mut *tx).await?;
    let Some(id) = row else { return Ok(false) };
    let mut state = portable::current(&mut tx, album).await?;
    let enabled = Category::MusicMetadata.read(&mut tx).await? == Destination::Album;
    if enabled && !state.keep_database && (state.issue.is_some() || !state.conflicts.is_empty()) {
        // Keep the version queued until the administrator has chosen whether
        // this copy should be recreated or remain catalog-only.
        return Ok(false);
    }
    if enabled && !state.keep_database && !disputed(&mut tx, album, id).await? {
        let profile = get(&mut tx, id).await?.document();
        if state.visible["artist"]["id"]
            .as_str()
            .is_some_and(|old| profile["id"] != old)
        {
            state.issue = Some("changed".into());
        } else {
            attach(&mut state, profile);
            if !state.pending {
                state.patch = if state.file.is_null() {
                    portable::Patch::Full
                } else {
                    portable::Patch::Artist
                };
            }
            state.references.standalone = false;
            state.pending = true;
            state.repair_version = None;
        }
        portable::save(&mut tx, album, &state).await?;
    }
    sqlx::query("UPDATE artist_updates SET metadata=0 WHERE album_id=?")
        .bind(album)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM artist_updates WHERE album_id=? AND NOT portrait")
        .bind(album)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(enabled && state.pending)
}

pub async fn propagate(
    db: &Db,
    root: &Path,
    data: Option<&Path>,
    artist: Option<i64>,
    cancelled: impl Fn() -> bool,
) -> sqlx::Result<()> {
    let albums = sqlx::query_scalar::<_, i64>(
        "SELECT album_id FROM artist_updates WHERE (?1 IS NULL OR artist_id=?1) AND (metadata OR portrait)",
    )
    .bind(artist)
    .fetch_all(db.read())
    .await?;
    for album in albums {
        if cancelled() {
            break;
        }
        let _guard = sync::lock(album).await;
        let metadata = prepare(db, album).await?;
        let photo = if let Some(data) = data {
            portraits::flush(db, root, album, data).await?
        } else {
            false
        };
        if metadata || photo {
            sync::flush(db, root, album).await?;
        }
    }
    Ok(())
}

pub fn background(db: &Db, root: Option<&Path>, data: Option<&Path>, artist: Option<i64>) {
    let Some(root) = root.map(Path::to_owned) else {
        return;
    };
    let data = data.map(Path::to_owned);
    let db = db.clone();
    tokio::spawn(async move {
        if let Err(error) = propagate(&db, &root, data.as_deref(), artist, || false).await {
            tracing::warn!(%error,"artist publication interrupted");
        }
    });
}
