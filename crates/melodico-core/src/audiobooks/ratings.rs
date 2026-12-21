use crate::{db::Db, library::Error};

pub async fn set(db: &Db, user: i64, id: i64, rating: Option<i64>) -> Result<(), Error> {
    if rating.is_some_and(|value| !(1..=5).contains(&value)) {
        return Err(Error::Invalid("rating goes from 1 to 5"));
    }
    let mut tx = db.begin_write().await?;
    super::available(&mut tx, id).await?;
    if let Some(rating) = rating {
        sqlx::query!(
            "INSERT INTO audiobook_ratings (user_id, book_id, rating) VALUES (?, ?, ?)
             ON CONFLICT (user_id, book_id)
             DO UPDATE SET rating = excluded.rating, updated_at = unixepoch()
             WHERE rating <> excluded.rating",
            user,
            id,
            rating
        )
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM audiobook_ratings WHERE user_id = ? AND book_id = ?",
            user,
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
