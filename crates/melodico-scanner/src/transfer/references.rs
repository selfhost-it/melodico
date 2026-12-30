//! Attach only references to matching local bytes when their categories and the
//! new document are being exported together. Never patch an existing document.
use super::{Finding, Item, Part, inspect};
use crate::{covers, lyrics, portable::State};
use melodico_core::{db::Db, settings::storage::Category};
use serde_json::json;
use std::path::Path;

pub(super) async fn include(
    db: &Db,
    root: &Path,
    data: &Path,
    album: i64,
    selection: &[Category],
    state: &mut State,
) -> sqlx::Result<()> {
    if selection.contains(&Category::MusicCovers) {
        let (artist, cover, stamp, photo_stamp, photo_hash) =
            sqlx::query_as::<_, (Option<i64>, bool, String, Option<String>, Option<String>)>(
                "SELECT r.id, json_extract(a.override_values,'$.cover_source') IS 'deezer',
                coalesce(json_extract(d.state,'$.cover.choice.updated_at'),
                         strftime('%Y-%m-%dT%H:%M:%SZ',a.updated_at,'unixepoch')),
                p.photo_updated,p.photo_hash
             FROM albums a LEFT JOIN artists r ON a.album_artist_id=r.id AND r.image_ref IS NOT NULL
             LEFT JOIN artist_profiles p ON p.artist_id=r.id AND p.photo_ref=r.image_ref
             LEFT JOIN album_documents d ON a.id=d.album_id WHERE a.id=?",
            )
            .bind(album)
            .fetch_one(db.read())
            .await?;
        if cover
            && inspect::check(
                db,
                root,
                data,
                Item {
                    album,
                    part: Part::Cover,
                    id: album,
                },
            )
            .await?
                == Finding::Matching
        {
            state.references.remember_cover(&state.visible["cover"]);
            let reference = json!({"path":"cover.jpg","updatedAt":stamp});
            state.cover.link_export(&state.visible["cover"], &reference);
            state.visible["cover"] = reference;
        }
        if let Some(id) = artist
            && inspect::check(
                db,
                root,
                data,
                Item {
                    album,
                    part: Part::Portrait,
                    id,
                },
            )
            .await?
                == Finding::Matching
        {
            state
                .references
                .remember_photo(&state.visible["artist"]["photo"]);
            let mut reference = json!({"path":"artist.jpg"});
            if let Some(date) = photo_stamp {
                reference["updatedAt"] = json!(date);
            }
            if let Some(hash) = photo_hash {
                reference["sha256"] = json!(hash);
            }
            state.visible["artist"]["photo"] = reference;
        }
    }
    if selection.contains(&Category::MusicLyrics) {
        texts(db, root, data, album, state).await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Text {
    id: i64,
    origin: String,
    stamp: String,
    body: Option<String>,
    duration: i64,
    fingerprint: String,
}

async fn texts(
    db: &Db,
    root: &Path,
    data: &Path,
    album: i64,
    state: &mut State,
) -> sqlx::Result<()> {
    let rows=sqlx::query_as::<_,Text>(
        "SELECT t.id,l.origin,coalesce(l.updated_at,strftime('%Y-%m-%dT%H:%M:%SZ',t.updated_at,'unixepoch')) AS stamp,
                l.body, coalesce(l.duration_ms,t.duration_ms) AS duration,t.fingerprint
         FROM tracks t JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
         WHERE t.album_id=? AND t.missing_since IS NULL AND l.retry_at IS NULL
           AND l.issue IS NULL AND NOT l.pending"
    ).bind(album).fetch_all(db.read()).await?;
    for text in rows {
        let Some(i) = state.ids.iter().position(|&id| id == text.id) else {
            continue;
        };
        let track = &mut state.visible["tracks"][i];
        if track["fingerprint"] != text.fingerprint {
            continue;
        }
        let mut reference = json!({"updatedAt":text.stamp,
            "source": if text.origin=="lrclib" {"lrclib"} else {"manual"}});
        if let Some(body) = text.body {
            let item = Item {
                album,
                part: Part::Lyrics,
                id: text.id,
            };
            if inspect::check(db, root, data, item).await? != Finding::Matching {
                continue;
            }
            let Ok(lines) = serde_json::from_str::<Vec<lyrics::Line>>(&body) else {
                continue;
            };
            let Ok((extension, bytes)) = lyrics::encode(&lines) else {
                continue;
            };
            let timed = extension == "lrc";
            let Some(path) = track["path"].as_str() else {
                continue;
            };
            reference[if timed { "synced" } else { "plain" }] =
                json!(Path::new(path).with_extension(extension));
            reference["sha256"] = json!(covers::hash(&bytes));
            if timed {
                reference["durationMs"] = json!(text.duration);
            }
        } else {
            reference["instrumental"] = json!(true);
        }
        state
            .references
            .lyrics
            .insert(text.id, track["lyrics"].clone());
        track["lyrics"] = reference;
    }
    Ok(())
}
