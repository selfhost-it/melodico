//! The history of the radio: one row each time a user starts a station.

use super::Summary;
use crate::db::Db;

/// A start of a station.
#[derive(Clone, Debug, PartialEq, serde::Serialize, utoipa::ToSchema)]
#[schema(as = RadioListen)]
pub struct Listen {
    #[serde(flatten)]
    pub station: Summary,
    /// Unix seconds.
    pub started_at: i64,
}

/// Notes that `user` started to listen to the station `id` now.
pub async fn add(db: &Db, user: i64, id: &str) -> Result<(), String> {
    sqlx::query!(
        "INSERT INTO radio_history (user_id, station, started_at) VALUES (?, ?, unixepoch())",
        user,
        id
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio history: {e}"))?;
    Ok(())
}

/// The last `limit` starts of `user`, the latest first, of the stations the user can still see.
pub async fn recent(db: &Db, user: i64, limit: i64) -> Result<Vec<Listen>, String> {
    let rows = sqlx::query!(
        r#"SELECT h.station AS "id!: String",
                  COALESCE(s.name, c.name) AS "name!: String",
                  COALESCE(s.homepage, c.homepage) AS "homepage!: String",
                  COALESCE(s.countrycode, '') AS "countrycode!: String",
                  s.place AS "place?: String",
                  COALESCE(s.tags, '') AS "tags!: String",
                  COALESCE(s.codec, '') AS "codec!: String",
                  COALESCE(s.bitrate, 0) AS "bitrate!: i64",
                  s.uuid IS NULL AS "custom!: bool",
                  h.started_at
           FROM radio_history AS h
           LEFT JOIN radio_stations AS s ON s.uuid = h.station
           LEFT JOIN radio_custom_stations AS c
               ON c.id = h.station AND (c.owner_id = h.user_id OR c.published = 1)
           WHERE h.user_id = ? AND (s.uuid IS NOT NULL OR c.id IS NOT NULL)
           ORDER BY h.started_at DESC, h.id DESC
           LIMIT ?"#,
        user,
        limit
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| format!("radio history: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|r| Listen {
            station: Summary {
                id: r.id,
                name: r.name,
                homepage: r.homepage,
                countrycode: r.countrycode,
                place: r.place,
                tags: r.tags,
                codec: r.codec,
                bitrate: r.bitrate,
                custom: r.custom,
            },
            started_at: r.started_at,
        })
        .collect())
}

#[cfg(test)]
mod tests;
