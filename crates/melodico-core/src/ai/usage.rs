//! The daily limits of the AI functions: each user may call each function a number of
//! times a day, and the server as a whole a number of text and of image calls a day. A call counts
//! in `ai_usage` before it starts, so concurrent calls never go over a limit. See docs/ai.md.

use serde::{Deserialize, Serialize};

use super::Function;
use crate::db::Db;

/// The key of the limits in `settings`.
pub const LIMITS_KEY: &str = "ai.limits";

/// The highest limit an admin may set.
pub const LIMIT_MAX: u32 = 100_000;

/// The calls a day: per user and function, and for the whole server. 0 turns the calls off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = AiLimits)]
pub struct Limits {
    /// Each text function, per user.
    pub user_text: u32,
    /// The images, per user.
    pub user_images: u32,
    /// Every text function of every user.
    pub server_text: u32,
    /// The images of every user.
    pub server_images: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            user_text: 50,
            user_images: 10,
            server_text: 500,
            server_images: 100,
        }
    }
}

/// Why a call may not start today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    /// The user reached the limit of the function.
    User,
    /// The server reached its limit for text or for images.
    Server,
}

/// The limits as they apply now: the defaults if never set or not valid.
pub async fn limits(db: &Db) -> Limits {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", LIMITS_KEY)
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(Some(value)) => serde_json::from_str(&value).unwrap_or_default(),
        Ok(None) => Limits::default(),
        Err(e) => {
            tracing::warn!(error = %e, "AI limits not read: the defaults apply");
            Limits::default()
        }
    }
}

/// Today in the server's local time, as `YYYY-MM-DD`: the day the counters count in.
pub fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

/// Counts a call of `function` by `user_id` on `day`, if neither the user nor the server reached
/// its limit; else what was reached. One statement: two calls at once never both take the last one.
pub async fn take(
    db: &Db,
    user_id: i64,
    function: Function,
    day: &str,
    limits: Limits,
) -> sqlx::Result<Result<(), Reached>> {
    let name = function.as_str();
    let image = function.image();
    let (user_limit, server_limit) = if image {
        (limits.user_images, limits.server_images)
    } else {
        (limits.user_text, limits.server_text)
    };
    let taken = sqlx::query!(
        "INSERT INTO ai_usage (user_id, function, day, count)
         SELECT ?1, ?2, ?3, 1
         WHERE COALESCE((SELECT count FROM ai_usage
                         WHERE user_id = ?1 AND function = ?2 AND day = ?3), 0) < ?4
           AND COALESCE((SELECT SUM(count) FROM ai_usage
                         WHERE day = ?3 AND (function = 'cover_image') = ?5), 0) < ?6
         ON CONFLICT (user_id, function, day) DO UPDATE SET count = count + 1",
        user_id,
        name,
        day,
        user_limit,
        image,
        server_limit
    )
    .execute(db.write())
    .await?
    .rows_affected();
    if taken == 1 {
        return Ok(Ok(()));
    }
    let used = used(db, user_id, function, day).await?;
    Ok(Err(if used >= i64::from(user_limit) {
        Reached::User
    } else {
        Reached::Server
    }))
}

/// Return the reservation for a failed provider call on its original day.
/// A count of zero is represented by the absence of the row.
pub async fn give_back(db: &Db, user_id: i64, function: Function, day: &str) -> sqlx::Result<()> {
    let name = function.as_str();
    let mut tx = db.begin_write().await?;
    sqlx::query!(
        "DELETE FROM ai_usage WHERE user_id=? AND function=? AND day=? AND count=1",
        user_id,
        name,
        day
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE ai_usage SET count=count-1
        WHERE user_id=? AND function=? AND day=? AND count>1",
        user_id,
        name,
        day
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// The calls of `function` by `user_id` on `day`.
pub async fn used(db: &Db, user_id: i64, function: Function, day: &str) -> sqlx::Result<i64> {
    let name = function.as_str();
    let count = sqlx::query_scalar!(
        "SELECT count FROM ai_usage WHERE user_id = ? AND function = ? AND day = ?",
        user_id,
        name,
        day
    )
    .fetch_optional(db.write())
    .await?;
    Ok(count.unwrap_or(0))
}

#[cfg(test)]
mod tests;
