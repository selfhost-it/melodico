//! Read only files belonging to known identities. Never manufacture an artist
//! from a directory name or match a profile by name.
use super::{files, lock};
use crate::{
    Scope,
    portable::Document,
    progress::Observer,
    scan::{ScanError, blocking},
};
use melodico_core::db::Db;
use sqlx::types::Json;
use std::path::Path;

pub(crate) async fn scan(
    db: &Db,
    root: &Path,
    scope: &Scope,
    progress: &dyn Observer,
) -> Result<(), ScanError> {
    let all = scope.contains(".melodico/artists");
    let albums = scope
        .album_ids(db, |p| p.ends_with("/melodico.json"))
        .await?;
    let names = if all {
        let path = root.to_path_buf();
        blocking(move || files::directories(&path))
            .await?
            .unwrap_or_default()
    } else if let Scope::Partial(paths) = scope {
        paths
            .iter()
            .filter_map(|path| {
                let item = path.strip_prefix(".melodico/artists/")?;
                Some(item.strip_suffix("/artist.json").unwrap_or(item).to_owned())
            })
            .collect()
    } else {
        Vec::new()
    };
    // A UUID-only link does not create an inline copy. Include its album
    // directly, even on a watcher pass with an empty legacy refresh queue.
    let rows=sqlx::query_as::<_,(i64,String,Option<String>)>(
        "SELECT p.artist_id,p.uuid,s.stamp FROM artist_profiles p
         LEFT JOIN shared_profiles s USING(artist_id,uuid)
         WHERE p.artist_id IN (
            SELECT p.artist_id FROM json_each(?1) u CROSS JOIN artist_profiles p ON p.uuid=u.value
            UNION ALL SELECT artist_id FROM shared_profiles WHERE ?2
            UNION ALL SELECT a.album_artist_id FROM json_each(?3) j CROSS JOIN albums a ON a.id=j.value
         ) AND EXISTS(SELECT 1 FROM albums WHERE album_artist_id=p.artist_id AND track_count>0)")
        .bind(Json(names)).bind(all).bind(albums).fetch_all(db.read()).await?;
    for (id, uuid, known) in rows {
        if progress.cancelled() {
            break;
        }
        let _lock = lock(id).await;
        let (path, name) = (root.to_owned(), uuid.clone());
        let Ok(Some((doc, stamp, observed))) =
            blocking(move || inspect(&path, &name, known.as_deref())).await?
        else {
            continue;
        };
        let mut tx = db.begin_write().await?;
        let Some((hash,pending,local))=sqlx::query_as::<_,(Option<String>,bool,bool)>(
            "SELECT s.hash,coalesce(s.pending,0),p.local
             FROM artist_profiles p LEFT JOIN shared_profiles s ON s.artist_id=p.artist_id AND s.uuid=p.uuid
             WHERE p.artist_id=? AND p.uuid=?")
            .bind(id).bind(&uuid).fetch_optional(&mut *tx).await? else{continue};
        // The export queue owns the unresolved choice. A watcher can see
        // the competing file even before the first retry. Do not import it
        // and subsequently mistake it for the original export source.
        if !matches!(doc, Document::Missing)
            && hold_export(&mut tx, id, observed.as_deref()).await?
        {
            tx.commit().await?;
            continue;
        }
        let incoming = match doc {
            Document::Missing if hash.is_none() => None,
            Document::Valid { value, hash: next } if value["artist"]["id"] == uuid => {
                let same = hash.as_ref() == Some(&next);
                let profile = &value["artist"];
                let current = super::super::get(&mut tx, id).await?.document();
                if (pending && !same && &current != profile)
                    || (local
                        && current["deezerId"]["value"] != profile["deezerId"]["value"]
                        && &current != profile
                        && !same)
                {
                    Some((None, true))
                } else {
                    if !pending && !same {
                        sqlx::query(
                            "UPDATE artist_profiles SET profile=?,bound=1 WHERE artist_id=?",
                        )
                        .bind(Json(profile))
                        .bind(id)
                        .execute(&mut *tx)
                        .await?;
                        sqlx::query("UPDATE artists SET deezer_artist_id=coalesce(?,deezer_artist_id),mbid=coalesce(?,mbid) WHERE id=?")
                            .bind(profile["deezerId"]["value"].as_i64()).bind(profile["musicBrainzArtist"]["value"].as_str())
                            .bind(id).execute(&mut *tx).await?;
                    }
                    sqlx::query("UPDATE artist_copies SET profile_conflict=0 WHERE artist_id=? AND profile_conflict")
                        .bind(id).execute(&mut *tx).await?;
                    Some((Some(next), false))
                }
            }
            _ => Some((None, true)),
        };
        if let Some((new_hash, blocked)) = incoming {
            sqlx::query("INSERT INTO shared_profiles(artist_id,uuid,hash,conflict,stamp,observed) VALUES(?,?,?,?,?,?)
              ON CONFLICT(artist_id) DO UPDATE SET stamp=excluded.stamp,observed=excluded.observed,hash=coalesce(excluded.hash,hash),conflict=excluded.conflict")
                .bind(id).bind(&uuid).bind(new_hash).bind(blocked).bind(stamp).bind(observed).execute(&mut *tx).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

// A transient filesystem error does not decide a conflict. The stamp is
// used only to skip unchanged input, never to choose data.
type Observation = (Document, Option<String>, Option<String>);
fn inspect(root: &Path, uuid: &str, known: Option<&str>) -> std::io::Result<Option<Observation>> {
    use rustix::fs::{Mode, OFlags, openat};
    use std::os::unix::fs::MetadataExt;
    let metadata = (|| -> std::io::Result<_> {
        let dir = crate::portable::directory(root, Path::new(&files::folder(uuid)))?;
        let file: std::fs::File = openat(
            &dir,
            "artist.json",
            OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )?
        .into();
        file.metadata()
    })();
    let m = match metadata {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Some((Document::Missing, None, None)));
        }
        result => result?,
    };
    let stamp = format!(
        "{}:{}:{}:{}.{}:{}.{}",
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    );
    if known == Some(&stamp) {
        return Ok(None);
    }
    let doc = files::read(root, uuid)?;
    if matches!(doc, Document::Unreadable) && m.is_file() && m.nlink() == 1 {
        return Ok(None);
    }
    let observed = match &doc {
        Document::Valid { hash, .. } => Some(hash.clone()),
        Document::Invalid(_) => files::competing(root, uuid),
        _ => None,
    };
    Ok(Some((doc, Some(stamp), observed)))
}

async fn hold_export(
    conn: &mut sqlx::SqliteConnection,
    id: i64,
    hash: Option<&str>,
) -> sqlx::Result<bool> {
    let held = sqlx::query(
        "UPDATE collection_failures SET revision=coalesce(?2,''),conflict=1
         WHERE kind='artist_metadata' AND item_id=?1 AND album_id IN (
         SELECT id FROM albums WHERE album_artist_id=?1 AND track_count>0)",
    )
    .bind(id)
    .bind(hash)
    .execute(conn)
    .await?;
    Ok(held.rows_affected() != 0)
}
