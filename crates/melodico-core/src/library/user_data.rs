//! What a user does with the music: ratings, favorites and disabled tracks. Each user has
//! their own. The rating of an album is the one the user gives it (Subsonic reads it); the album page
//! shows the average of the ratings of its tracks apart.

use serde::{Deserialize, Serialize};

use super::Error;
use crate::db::Db;

/// What a rating or a favorite is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[schema(as = ItemKind)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Track,
    Album,
    Artist,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Track => "track",
            Kind::Album => "album",
            Kind::Artist => "artist",
        }
    }
}

/// Ok if the library shows the `kind` `id`: a present track, an album with present tracks, an
/// artist.
async fn check(db: &Db, kind: Kind, id: i64) -> Result<(), Error> {
    let found = match kind {
        Kind::Track => {
            sqlx::query_scalar!(
                r#"SELECT id AS "id!" FROM tracks WHERE id = ? AND missing_since IS NULL"#,
                id
            )
            .fetch_optional(db.read())
            .await?
        }
        Kind::Album => {
            sqlx::query_scalar!(
                r#"SELECT id AS "id!" FROM albums WHERE id = ? AND track_count > 0"#,
                id
            )
            .fetch_optional(db.read())
            .await?
        }
        Kind::Artist => {
            sqlx::query_scalar!(r#"SELECT id AS "id!" FROM artists WHERE id = ?"#, id)
                .fetch_optional(db.read())
                .await?
        }
    };
    found.map(|_| ()).ok_or(Error::NotFound)
}

/// Sets the rating (1 to 5) of the user `user` on `kind` `id`; None removes it. The same rating
/// again keeps `updated_at`, so the mixes of the day do not change.
pub async fn rate(
    db: &Db,
    user: i64,
    kind: Kind,
    id: i64,
    rating: Option<u8>,
) -> Result<(), Error> {
    let kind_name = kind.as_str();
    let Some(rating) = rating else {
        sqlx::query!(
            "DELETE FROM ratings WHERE user_id = ? AND kind = ? AND ref_id = ?",
            user,
            kind_name,
            id
        )
        .execute(db.write())
        .await?;
        return Ok(());
    };
    if !(1..=5).contains(&rating) {
        return Err(Error::Invalid("rating goes from 1 to 5"));
    }
    check(db, kind, id).await?;
    let rating = i64::from(rating);
    sqlx::query!(
        "INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, kind, ref_id)
         DO UPDATE SET rating = excluded.rating, updated_at = unixepoch()
         WHERE rating <> excluded.rating",
        user,
        kind_name,
        id,
        rating
    )
    .execute(db.write())
    .await?;
    Ok(())
}

/// Adds `kind` `id` to the favorites of the user `user` (`on`), or takes it out.
pub async fn favor(db: &Db, user: i64, kind: Kind, id: i64, on: bool) -> Result<(), Error> {
    let kind_name = kind.as_str();
    if on {
        check(db, kind, id).await?;
        sqlx::query!(
            "INSERT INTO favorites (user_id, kind, ref_id) VALUES (?, ?, ?) ON CONFLICT DO NOTHING",
            user,
            kind_name,
            id
        )
        .execute(db.write())
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM favorites WHERE user_id = ? AND kind = ? AND ref_id = ?",
            user,
            kind_name,
            id
        )
        .execute(db.write())
        .await?;
    }
    Ok(())
}

/// Disables the track `track` for the user `user` (`on`): it is not played for them. Or enables
/// it again.
pub async fn disable(db: &Db, user: i64, track: i64, on: bool) -> Result<(), Error> {
    if on {
        check(db, Kind::Track, track).await?;
        sqlx::query!(
            "INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, ?) ON CONFLICT DO NOTHING",
            user,
            track
        )
        .execute(db.write())
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM disabled_tracks WHERE user_id = ? AND track_id = ?",
            user,
            track
        )
        .execute(db.write())
        .await?;
    }
    Ok(())
}
