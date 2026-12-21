//! Rename the first alias if possible. Move references before deleting any remaining aliases.
use super::{Author, Edition, Work};
use sqlx::SqliteConnection;

pub(super) async fn work(tx: &mut SqliteConnection, provider: &str, w: &Work) -> sqlx::Result<()> {
    for alias in w.aliases.iter().filter(|a| *a != &w.id) {
        sqlx::query(
            "UPDATE OR IGNORE book_works SET provider_id=? WHERE provider=? AND provider_id=?",
        )
        .bind(&w.id)
        .bind(provider)
        .bind(alias)
        .execute(&mut *tx)
        .await?;
        let Some((old, new)) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT a.id,b.id FROM book_works a JOIN book_works b ON a.provider=b.provider
             WHERE a.provider=? AND a.provider_id=? AND b.provider_id=?",
        )
        .bind(provider)
        .bind(alias)
        .bind(&w.id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            continue;
        };
        sqlx::query("UPDATE audiobook_imports SET work_id=? WHERE work_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE book_editions SET work_id=? WHERE work_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE OR IGNORE book_work_authors SET work_id=? WHERE work_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM book_works WHERE id=?")
            .bind(old)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub(super) async fn edition(
    tx: &mut SqliteConnection,
    provider: &str,
    e: &Edition,
) -> sqlx::Result<()> {
    for alias in e.aliases.iter().filter(|a| *a != &e.id) {
        sqlx::query(
            "UPDATE OR IGNORE book_editions SET provider_id=? WHERE provider=? AND provider_id=?",
        )
        .bind(&e.id)
        .bind(provider)
        .bind(alias)
        .execute(&mut *tx)
        .await?;
        let Some((old, new)) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT a.id,b.id FROM book_editions a JOIN book_editions b ON a.provider=b.provider
             WHERE a.provider=? AND a.provider_id=? AND b.provider_id=?",
        )
        .bind(provider)
        .bind(alias)
        .bind(&e.id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            continue;
        };
        sqlx::query("UPDATE audiobook_imports SET edition_id=? WHERE edition_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM book_editions WHERE id=?")
            .bind(old)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub(super) async fn author(
    tx: &mut SqliteConnection,
    provider: &str,
    a: &Author,
) -> sqlx::Result<()> {
    for alias in a.aliases.iter().filter(|name| *name != &a.id) {
        sqlx::query(
            "UPDATE OR IGNORE book_authors SET provider_id=? WHERE provider=? AND provider_id=?",
        )
        .bind(&a.id)
        .bind(provider)
        .bind(alias)
        .execute(&mut *tx)
        .await?;
        let Some((old, new)) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT a.id,b.id FROM book_authors a JOIN book_authors b ON a.provider=b.provider
             WHERE a.provider=? AND a.provider_id=? AND b.provider_id=?",
        )
        .bind(provider)
        .bind(alias)
        .bind(&a.id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            continue;
        };
        sqlx::query("UPDATE book_authors SET
            photo_ref=coalesce(photo_ref,prior.photo),photo_hash=coalesce(photo_hash,prior.hash),
            works=CASE WHEN works_total IS NULL THEN prior.bibliography ELSE works END,
            works_total=coalesce(works_total,prior.total)
            FROM (SELECT photo_ref AS photo,photo_hash AS hash,works AS bibliography,works_total AS total
                FROM book_authors WHERE id=?) prior WHERE id=?").bind(old).bind(new).execute(&mut *tx).await?;
        sqlx::query("UPDATE OR IGNORE book_work_authors SET author_id=? WHERE author_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE audiobook_authors SET book_author_id=? WHERE book_author_id=?")
            .bind(new)
            .bind(old)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM book_authors WHERE id=?")
            .bind(old)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}
