//! Permission failures and retry counters are private to the audiobook library.
use crate::transfer::Saves;
use melodico_core::{config::media::Reason, db::Db};
use sqlx::types::Json;
use std::path::{Path, PathBuf};

pub async fn failures(db: &Db) -> sqlx::Result<Vec<(i64, PathBuf, Reason)>> {
    let rows=sqlx::query_as::<_,(i64,String,Json<Reason>)>(
        "SELECT id,folder_path,json_quote(coalesce(json_extract(state,'$.failure'),json_extract(state,'$.cover.failure')))
         FROM book_documents JOIN audiobooks ON book_id=id WHERE missing_since IS NULL
         AND (json_extract(state,'$.failure') IS NOT NULL OR json_extract(state,'$.cover.failure') IS NOT NULL)")
        .fetch_all(db.read()).await?;
    Ok(rows
        .into_iter()
        .map(|(id, path, Json(reason))| (id, path.into(), reason))
        .collect())
}

pub async fn clear_access_error(db: &Db, id: i64, path: &Path) -> sqlx::Result<()> {
    let _guard = super::GATE.lock().await;
    sqlx::query("UPDATE book_documents SET state=json_set(state,'$.failure',NULL,'$.cover.failure',NULL)
        WHERE book_id=? AND EXISTS(SELECT 1 FROM audiobooks WHERE id=book_id AND folder_path=? AND missing_since IS NULL)")
        .bind(id).bind(path.to_string_lossy()).execute(db.write()).await?;
    Ok(())
}

pub async fn saves(db: &Db) -> sqlx::Result<Saves> {
    let (done,pending,conflicts)=sqlx::query_as::<_,(i64,i64,i64)>(
        "SELECT coalesce(sum(done),0),coalesce(sum(pending),0),coalesce(sum(conflict),0) FROM book_save_status"
    ).fetch_one(db.read()).await?;
    Ok(Saves {
        done,
        pending,
        conflicts,
    })
}

pub async fn queued(db: &Db) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT DISTINCT slot FROM book_save_status WHERE pending")
        .fetch_all(db.read())
        .await
}

pub async fn results(db: &Db, prior: Vec<String>, pending: i64) -> sqlx::Result<Saves> {
    let (done, conflicts) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT count(DISTINCT slot) FILTER(WHERE done),count(DISTINCT slot) FILTER(WHERE conflict)
        FROM book_save_status WHERE slot IN (SELECT value FROM json_each(?))",
    )
    .bind(sqlx::types::Json(prior))
    .fetch_one(db.read())
    .await?;
    Ok(Saves {
        done,
        pending,
        conflicts,
    })
}
