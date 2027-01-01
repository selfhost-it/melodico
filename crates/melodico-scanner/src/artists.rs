//! Shared artist profiles. The queue belongs to the confirmed edit, never to a scan
//! or format upgrade. A shared file is identified by its portable UUID.
pub(crate) mod identity;
pub mod portraits;
pub(crate) mod recover;
pub(crate) mod shared;

use crate::portable;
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

/// Reference the shared identity from a new album. Retain a legacy photo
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
        // A new document carries the stable link only. Do not silently drop
        // hand-written metadata or photographs from a legacy album.
        if state.file["artist"].is_object()
            && state.visible["artist"].is_object()
            && state.visible["artist"]["id"]
                .as_str()
                .is_none_or(|old| old == artist.uuid)
        {
            state.visible["artist"]["id"] = json!(artist.uuid);
            return Ok(());
        }
        let profile = json!({"id":artist.uuid});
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
    if Category::ArtistMetadata.read(db).await? == Destination::Album {
        queue(db, id, true).await?;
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
    if Category::ArtistMetadata.read(db).await? == Destination::Album
        && !disputed(db, album, id).await?
    {
        queue(db, id, false).await?;
    }
    if import.is_some() {
        portraits::available(db, album, id).await?;
    }
    include(db, album, state).await?;
    state.patch = crate::portable::Patch::Full;
    Ok(())
}

async fn queue(db: &mut SqliteConnection, id: i64, selected: bool) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO shared_profiles(artist_id,uuid,pending)
        SELECT artist_id,uuid,1 FROM artist_profiles WHERE artist_id=?1 AND EXISTS(SELECT 1 FROM albums WHERE album_artist_id=?1 AND track_count>0)
        ON CONFLICT(artist_id) DO UPDATE SET pending=1,failure=NULL WHERE ?2 OR (hash IS NULL AND NOT conflict)",
    )
    .bind(id).bind(selected)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn propagate(
    db: &Db,
    root: &Path,
    data: Option<&Path>,
    artist: Option<i64>,
    cancelled: impl Fn() -> bool,
) -> sqlx::Result<()> {
    shared::propagate(db, root, artist, &cancelled).await?;
    if let Some(data) = data {
        portraits::propagate_shared(db, root, data, artist, &cancelled).await?;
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
