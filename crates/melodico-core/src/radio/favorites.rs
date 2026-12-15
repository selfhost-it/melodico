//! The favorite stations of each user, in the user's order. A favorite names a station of
//! the catalog or a personal one by its id; one the user cannot see now (out of the catalog since the
//! last update, or no longer published) stays, but is not listed.

use super::{Summary, source};
use crate::db::Db;

/// Adds the station `id` at the end of the favorites of `user`. False if the user cannot see the
/// station. A favorite already there stays where it is.
pub async fn add(db: &Db, user: i64, id: &str) -> Result<bool, String> {
    if source(db, user, id).await?.is_none() {
        return Ok(false);
    }
    sqlx::query!(
        "INSERT INTO radio_favorites (user_id, station, position)
         SELECT ?1, ?2, COALESCE(MAX(position) + 1, 0) FROM radio_favorites WHERE user_id = ?1
         ON CONFLICT (user_id, station) DO NOTHING",
        user,
        id
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio favorites: {e}"))?;
    Ok(true)
}

/// Takes the station `id` out of the favorites of `user`.
pub async fn remove(db: &Db, user: i64, id: &str) -> Result<(), String> {
    sqlx::query!(
        "DELETE FROM radio_favorites WHERE user_id = ? AND station = ?",
        user,
        id
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio favorites: {e}"))?;
    Ok(())
}

/// Puts the favorites `ids` of `user` first, in that order; the others follow in their order.
/// False, and nothing changes, if an id is not a favorite of the user or comes twice.
pub async fn reorder(db: &Db, user: i64, ids: &[String]) -> Result<bool, String> {
    let failed = |e: sqlx::Error| format!("radio favorites: {e}");
    let mut tx = db.begin_write().await.map_err(failed)?;
    let current = sqlx::query_scalar!(
        "SELECT station FROM radio_favorites WHERE user_id = ? ORDER BY position",
        user
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(failed)?;
    let Some(order) = order(&current, ids) else {
        return Ok(false);
    };
    for (position, id) in (0_i64..).zip(&order) {
        sqlx::query!(
            "UPDATE radio_favorites SET position = ? WHERE user_id = ? AND station = ?",
            position,
            user,
            id
        )
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    }
    tx.commit().await.map_err(failed)?;
    Ok(true)
}

/// The new order of the favorites `current`: `first`, then the others as they were. `None` if
/// `first` names an id that is not in `current`, or one twice.
pub(crate) fn order(current: &[String], first: &[String]) -> Option<Vec<String>> {
    let mut order: Vec<String> = Vec::with_capacity(current.len());
    for id in first {
        if !current.contains(id) || order.contains(id) {
            return None;
        }
        order.push(id.clone());
    }
    let rest: Vec<String> = current
        .iter()
        .filter(|id| !first.contains(id))
        .cloned()
        .collect();
    order.extend(rest);
    Some(order)
}

/// The favorites of `user` that the user can see, in the user's order.
pub async fn list(db: &Db, user: i64) -> Result<Vec<Summary>, String> {
    let rows = sqlx::query!(
        r#"SELECT f.station AS "id!: String",
                  COALESCE(s.name, c.name) AS "name!: String",
                  COALESCE(s.homepage, c.homepage) AS "homepage!: String",
                  COALESCE(s.countrycode, '') AS "countrycode!: String",
                  s.place AS "place?: String",
                  COALESCE(s.tags, '') AS "tags!: String",
                  COALESCE(s.codec, '') AS "codec!: String",
                  COALESCE(s.bitrate, 0) AS "bitrate!: i64",
                  s.uuid IS NULL AS "custom!: bool"
           FROM radio_favorites AS f
           LEFT JOIN radio_stations AS s ON s.uuid = f.station
           LEFT JOIN radio_custom_stations AS c
               ON c.id = f.station AND (c.owner_id = f.user_id OR c.published = 1)
           WHERE f.user_id = ? AND (s.uuid IS NOT NULL OR c.id IS NOT NULL)
           ORDER BY f.position"#,
        user
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| format!("radio favorites: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|r| Summary {
            id: r.id,
            name: r.name,
            homepage: r.homepage,
            countrycode: r.countrycode,
            place: r.place,
            tags: r.tags,
            codec: r.codec,
            bitrate: r.bitrate,
            custom: r.custom,
        })
        .collect())
}

#[cfg(test)]
mod tests;
