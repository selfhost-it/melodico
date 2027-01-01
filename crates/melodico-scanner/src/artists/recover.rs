//! Reconcile all observations of a component together. The scan order and
//! filesystem dates have no role, including on an incremental scan.
use crate::portable::State;
use jiff::Timestamp;
use serde_json::{Value, json};
use sqlx::{SqliteConnection, types::Json};
use std::collections::BTreeMap;

pub(super) fn latest<'a>(
    copies: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<Option<&'a str>, ()> {
    // Identical contents share the best available date. Never vote by copy count.
    let mut dates = BTreeMap::<_, Option<Timestamp>>::new();
    let now = Timestamp::now();
    for (key, stamp) in copies {
        let time = stamp
            .and_then(|t| t.parse::<Timestamp>().ok())
            .filter(|t| *t <= now);
        let date = dates.entry(key).or_default();
        *date = (*date).max(time);
    }
    if dates.len() < 2 {
        return Ok(dates.into_keys().next());
    }
    if dates.values().any(Option::is_none) {
        return Err(());
    }
    let best = dates.values().copied().max().flatten();
    let mut winners = dates.into_iter().filter(|(_, t)| *t == best);
    let winner = winners.next().map(|(key, _)| key);
    if winners.next().is_some() {
        Err(())
    } else {
        Ok(winner)
    }
}

/// Persist the invalidation in the observation transaction. A later scan
/// can skip the unchanged file even if selection was interrupted.
pub(super) async fn invalidate(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    sqlx::query("INSERT OR IGNORE INTO artist_refresh(artist_id) VALUES(?)")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn observe(
    db: &mut SqliteConnection,
    album: i64,
    state: &State,
) -> sqlx::Result<()> {
    if state.issue.is_some() || !state.conflicts.is_empty() || state.pending || state.file.is_null()
    {
        return Ok(());
    }
    let previous =
        sqlx::query_scalar::<_, i64>("SELECT artist_id FROM artist_copies WHERE album_id=?")
            .bind(album)
            .fetch_optional(&mut *db)
            .await?;
    let current = super::main_artist(db, album).await?;
    if let Some(old) = previous
        && current != previous
    {
        invalidate(db, old).await?;
    }
    let Some(id) = current else { return Ok(()) };
    if previous.is_some_and(|old| old != id) {
        sqlx::query("DELETE FROM artist_copies WHERE album_id=?")
            .bind(album)
            .execute(&mut *db)
            .await?;
    }
    let mut profile = state.visible["artist"].clone();
    if let Some(fields) = profile.as_object_mut() {
        fields.remove("photo");
    }
    // A UUID by itself links to the shared file, it is not an empty
    // competing profile. Ignore a date without any descriptive fields too.
    if profile.as_object().is_some_and(|o| {
        o.keys()
            .all(|key| matches!(key.as_str(), "id" | "updatedAt"))
    }) {
        profile = Value::Null;
    }
    let changed = if profile.as_object().is_none_or(serde_json::Map::is_empty) {
        if previous != Some(id) {
            return Ok(());
        }
        sqlx::query(
            "UPDATE artist_copies SET profile=NULL,profile_conflict=0
             WHERE album_id=? AND profile IS NOT NULL",
        )
        .bind(album)
        .execute(&mut *db)
        .await?
    } else {
        sqlx::query(
            "INSERT INTO artist_copies(album_id,artist_id,profile) VALUES(?,?,?)
             ON CONFLICT(album_id) DO UPDATE SET profile=excluded.profile
             WHERE artist_copies.profile IS NOT excluded.profile",
        )
        .bind(album)
        .bind(id)
        .bind(Json(profile))
        .execute(&mut *db)
        .await?
    };
    if changed.rows_affected() > 0 {
        invalidate(db, id).await?;
    }
    Ok(())
}

async fn reconcile(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM shared_profiles WHERE artist_id=? AND hash IS NOT NULL)",
    )
    .bind(id)
    .fetch_one(&mut *db)
    .await?
    {
        return Ok(());
    }
    let copies=sqlx::query_scalar::<_,Json<Value>>(
        "SELECT c.profile FROM artist_copies c JOIN albums a ON a.id=c.album_id
            AND a.album_artist_id=c.artist_id WHERE c.artist_id=? AND c.profile IS NOT NULL AND a.track_count>0")
        .bind(id).fetch_all(&mut *db).await?;
    if copies.is_empty() {
        return Ok(());
    }
    let mut contents = BTreeMap::<String, Value>::new();
    let mut candidates = Vec::new();
    for Json(mut value) in copies {
        let stamp = value.as_object_mut().and_then(|o| o.remove("updatedAt"));
        if let Some(fields) = value.as_object_mut() {
            fields.remove("id");
        }
        // Old album exports could credit the same value to different sources.
        // Compare the values, retaining the strongest attribution for each one.
        let mut comparable = value.clone();
        if let Some(fields) = comparable.as_object_mut() {
            for field in fields.values_mut() {
                if let Some(entry) = field.as_object_mut() {
                    entry.remove("source");
                }
            }
        }
        let key = comparable.to_string();
        let best = contents.entry(key.clone()).or_insert_with(|| value.clone());
        if let Some(fields) = value.as_object() {
            for (name, field) in fields {
                let rank = |v: &Value| match v["source"].as_str() {
                    Some("manual") => 2,
                    Some("deezer") => 1,
                    _ => 0,
                };
                if rank(field) > rank(&best[name]) {
                    best[name] = field.clone();
                }
            }
        }
        candidates.push((key, stamp.and_then(|v| v.as_str().map(str::to_owned))));
    }
    let chosen = latest(candidates.iter().map(|(k, t)| (k.as_str(), t.as_deref())));
    sqlx::query(
        "UPDATE artist_copies SET profile_conflict=? WHERE artist_id=? AND profile IS NOT NULL",
    )
    .bind(chosen.is_err())
    .bind(id)
    .execute(&mut *db)
    .await?;
    let Ok(Some(key)) = chosen else { return Ok(()) };
    let mut profile = contents.remove(key).expect("selected contents");
    if let Some(stamp) = candidates
        .iter()
        .filter(|(k, _)| k == key)
        .filter_map(|(_, t)| t.as_deref())
        .max_by_key(|t| t.parse::<Timestamp>().ok())
    {
        profile["updatedAt"] = json!(stamp);
    }
    let current = super::get(db, id).await?;
    profile["id"] = json!(current.uuid);
    let local =
        sqlx::query_scalar::<_, bool>("SELECT local FROM artist_profiles WHERE artist_id=?")
            .bind(id)
            .fetch_one(&mut *db)
            .await?;
    if local && let Some(previous) = current.profile.as_deref() {
        // The confirmed provider ID is independent of an older copy still in the folder.
        if profile["deezerId"] != previous["deezerId"] {
            profile["deezerId"] = previous["deezerId"].clone();
            profile["updatedAt"] = previous["updatedAt"].clone();
        }
    }
    sqlx::query("UPDATE artist_profiles SET profile=? WHERE artist_id=?")
        .bind(Json(&profile))
        .bind(id)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "UPDATE artists SET deezer_artist_id=coalesce(?,deezer_artist_id),
                mbid=coalesce(?,mbid) WHERE id=?",
    )
    .bind(profile["deezerId"]["value"].as_i64())
    .bind(profile["musicBrainzArtist"]["value"].as_str())
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// A pending document owns the displayed snapshot until the administrator
/// compares each changed field. A local provider choice remains protected even
/// when an external editor removes the ID or the entire artist section.
pub(crate) async fn protect(
    db: &mut SqliteConnection,
    album: i64,
    old: Option<&State>,
    next: &mut State,
) -> sqlx::Result<()> {
    let Some(old) = old else { return Ok(()) };
    if old.pending
        && next.issue.is_none()
        && let (Some(shown), Some(incoming)) = (
            old.visible["artist"]["id"].as_str(),
            next.file["artist"]["id"].as_str(),
        )
        && shown != incoming
        && next.baseline_hash != next.observed_hash
    {
        // A field-by-field choice cannot safely move an edit to a namesake.
        next.issue = Some("ambiguous".into());
        next.visible["artist"] = old.visible["artist"].clone();
        return Ok(());
    }
    if next.issue.is_some()
        || next.file.is_null()
        || (old.file["artist"] == next.file["artist"]
            && !old
                .conflicts
                .iter()
                .any(|field| field.starts_with("/artist/")))
    {
        return Ok(());
    }
    let saved = sqlx::query_scalar::<_, Json<Value>>(
        "SELECT profile FROM artist_profiles p JOIN albums a ON a.album_artist_id=p.artist_id
        WHERE a.id=? AND p.local=1 AND p.profile IS NOT NULL AND (?2 IS NULL OR p.uuid=?2)",
    )
    .bind(album)
    .bind(next.file["artist"]["id"].as_str())
    .fetch_optional(db)
    .await?;
    if old.pending
        && old.visible["artist"]["photo"] == old.file["artist"]["photo"]
        && old.file["artist"]["photo"] != next.file["artist"]["photo"]
    {
        let incoming = &next.file["artist"]["photo"];
        if !incoming.is_null() || next.visible["artist"].is_object() {
            assign(&mut next.visible["artist"], "photo", incoming);
        }
    }
    for key in [
        "name",
        "genres",
        "biography",
        "deezerId",
        "musicBrainzArtist",
    ] {
        let path = format!("/artist/{key}");
        let incoming = &next.file["artist"][key];
        let before = &old.file["artist"][key];
        let conflict = old.conflicts.contains(&path);
        if !conflict && incoming == before {
            continue;
        }
        let kept = if conflict || old.pending {
            &old.visible["artist"][key]
        } else if key == "deezerId"
            && let Some(local) = &saved
        {
            &local[key]
        } else {
            continue;
        };
        if kept["value"] == incoming["value"] {
            continue;
        }
        let mut alternative = incoming.clone();
        if incoming == before
            && let Some(previous) = old.alternatives.get(&path)
        {
            alternative = previous.clone();
        } else if !incoming.is_null()
            && incoming["source"] == before["source"]
            && incoming["value"] != before["value"]
        {
            alternative["source"] = json!("manual");
        }
        next.alternatives.insert(path.clone(), alternative);
        next.conflicts.push(path);
        let profile = &mut next.visible["artist"];
        if profile.is_null() {
            *profile = json!({});
        }
        if profile["id"].is_null()
            && let Some(id) = old.visible["artist"]
                .get("id")
                .or_else(|| saved.as_ref()?.get("id"))
        {
            profile["id"] = id.clone();
        }
        assign(profile, key, kept);
        next.local["artist"][key] = kept.clone();
    }
    Ok(())
}

fn assign(profile: &mut Value, key: &str, value: &Value) {
    if value.is_null() {
        if let Some(fields) = profile.as_object_mut() {
            fields.remove(key);
        }
    } else {
        profile[key] = value.clone();
    }
}

pub(crate) async fn resolved(
    db: &mut SqliteConnection,
    album: i64,
    state: &State,
) -> sqlx::Result<()> {
    let Some(id) = super::main_artist(db, album).await? else {
        return Ok(());
    };
    let mut profile = state.visible["artist"].clone();
    if let Some(fields) = profile.as_object_mut() {
        fields.remove("photo");
    }
    sqlx::query("UPDATE artists SET deezer_artist_id=? WHERE id=?")
        .bind(profile["deezerId"]["value"].as_i64())
        .bind(id)
        .execute(&mut *db)
        .await?;
    super::save_profile(db, id, &profile).await?;
    sqlx::query("DELETE FROM artist_updates WHERE album_id=? AND NOT portrait")
        .bind(album)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn refresh(
    db: &melodico_core::db::Db,
    observer: &dyn crate::progress::Observer,
) -> sqlx::Result<()> {
    let ids = sqlx::query_scalar("SELECT artist_id FROM artist_refresh")
        .fetch_all(db.read())
        .await?;
    for id in ids {
        if observer.cancelled() {
            break;
        }
        let mut tx = db.begin_write().await?;
        reconcile(&mut tx, id).await?;
        super::portraits::reconcile(&mut tx, id).await?;
        sqlx::query("DELETE FROM artist_refresh WHERE artist_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}
