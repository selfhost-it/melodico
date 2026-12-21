use crate::{db::Db, library::Error};

pub async fn set(db: &Db, user: i64, id: i64, on: bool) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    super::available(&mut tx, id).await?;
    sqlx::query(if on {
        "INSERT OR IGNORE INTO audiobook_favorites(user_id,book_id) VALUES(?,?)"
    } else {
        "DELETE FROM audiobook_favorites WHERE user_id=? AND book_id=?"
    })
    .bind(user)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
