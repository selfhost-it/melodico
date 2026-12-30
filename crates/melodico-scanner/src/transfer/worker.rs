use super::{Item, Outcome};
use melodico_core::{
    config::media::Reason,
    db::Db,
    jobs::{Job, JobFn, Prepare, Progress},
    settings::{self, storage::Category},
};
use serde::Serialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub const KIND: &str = "library_transfer";
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TransferStatus {
    #[serde(skip)]
    pub scope: sqlx::types::Json<Vec<Category>>,
    pub id: i64,
    pub state: String,
    pub total: i64,
    pub written: i64,
    pub kept: i64,
    pub failed: i64,
    pub full: bool,
    #[schema(required = true)]
    pub finished_at: Option<i64>,
}

pub async fn latest(db: &Db) -> sqlx::Result<Option<TransferStatus>> {
    sqlx::query_as(
        "SELECT coalesce(t.scope,t.categories) AS scope,j.id,j.state,t.total,t.written,t.kept,t.failed,t.full,j.finished_at
           FROM collection_transfer t JOIN jobs j ON j.id=t.job_id",
    )
    .fetch_optional(db.read())
    .await
}

pub fn resume(old: i64) -> Prepare {
    Box::new(move |tx, id| {
        Box::pin(async move {
            let changed=sqlx::query(
                    "UPDATE collection_transfer SET job_id=?,full=0 WHERE job_id=?
                     AND EXISTS (SELECT 1 FROM jobs WHERE id=job_id AND state IN ('cancelled','failed'))"
                ).bind(id).bind(old).execute(tx).await?;
            Ok(changed.rows_affected() == 1)
        })
    })
}
pub async fn prepare(
    db: &Db,
    music: Option<&Path>,
    data: &Path,
    values: Vec<(&'static str, String)>,
    categories: Vec<Category>,
) -> sqlx::Result<Option<Prepare>> {
    let candidates = super::items(db.read().acquire().await?.as_mut(), &categories).await?;
    let mut list = Vec::with_capacity(candidates.len());
    for item in candidates {
        // Missing archives are reported separately in the preview. Recheck
        // locally before committing a plan, without opening any recordings.
        if matches!(
            item.part,
            super::Part::Portrait | super::Part::Cover | super::Part::BookCover
        ) {
            match super::inspect::source(db, music, data, item).await {
                Ok(Err(super::Finding::Missing)) | Err(sqlx::Error::RowNotFound) => continue,
                Err(error) => return Err(error),
                _ => {}
            }
        }
        list.push(item);
    }
    if list.is_empty() {
        return Ok(None);
    }
    let total = i64::try_from(list.len()).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    let items = json!(list).to_string();
    let selection = json!(categories).to_string();
    let prepare: Prepare = Box::new(move |tx, id| {
        Box::pin(async move {
            settings::save_on(tx, &values).await?;
            sqlx::query(
                "INSERT OR REPLACE INTO collection_transfer(singleton,job_id,categories,scope,total)
                    VALUES(1,?1,?2,?2,?3)",
            )
            .bind(id)
            .bind(selection)
            .bind(total)
            .execute(&mut *tx)
            .await?;
            sqlx::query("INSERT OR REPLACE INTO collection_plan(singleton,items) VALUES(1,?)")
                .bind(items)
                .execute(tx)
                .await?;
            Ok(true)
        })
    });
    Ok(Some(prepare))
}

/// Check the initiating account and current queue after waiting for the
/// publication lock. A revocation interrupts the job without moving the cursor.
pub(super) async fn selection(db: &Db, part: super::Part) -> sqlx::Result<Vec<Category>> {
    let (categories, allowed) = sqlx::query_as::<_, (sqlx::types::Json<Vec<Category>>, bool)>(
        "SELECT t.categories,coalesce(u.role='admin' AND NOT u.disabled
          AND CASE WHEN ? THEN u.lib_audiobooks ELSE u.lib_music END,0)
         FROM collection_transfer t JOIN jobs j ON j.id=t.job_id
         LEFT JOIN users u ON u.id=CAST(substr(j.triggered_by,6) AS INTEGER)
          AND j.triggered_by='user:'||u.id",
    )
    .bind(part.is_book())
    .fetch_one(db.read())
    .await?;
    if categories.contains(&part.category()) && !allowed {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(categories.0)
}

pub fn job(db: Db, root: Option<PathBuf>, books: Option<PathBuf>, data: &Path) -> JobFn {
    let data = data.to_owned();
    Arc::new(move |job| {
        let (db, root, data) = (db.clone(), root.clone(), data.clone());
        let books = books.clone();
        Box::pin(async move {
            run(&db, root.as_deref(), books.as_deref(), &data, &job)
                .await
                .map_err(|_| "Collection transfer interrupted".to_string())?
                .then_some(())
                .ok_or_else(|| "Collection transfer stopped".into())
        })
    })
}

async fn run(
    db: &Db,
    music: Option<&Path>,
    books: Option<&Path>,
    data: &Path,
    job: &Job,
) -> sqlx::Result<bool> {
    let status = latest(db)
        .await?
        .filter(|t| t.id == job.id())
        .ok_or(sqlx::Error::RowNotFound)?;
    let plan: String = sqlx::query_scalar("SELECT items FROM collection_plan")
        .fetch_one(db.read())
        .await?;
    let list: Vec<Item> =
        serde_json::from_str(&plan).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let mut done = status.written + status.kept + status.failed;
    for item in list
        .into_iter()
        .skip(usize::try_from(done).unwrap_or_default())
    {
        if job.is_cancelled() {
            break;
        }
        let book = item.part.is_book();
        let root = if book { books } else { music };
        let Some(root) = root else {
            return Ok(false);
        };
        let result = super::copy(db, root, data, item, false).await?;
        if !advance(db, job.id(), result).await? {
            return Ok(false);
        }
        done += 1;
        // Exact counts and errors are available only from the scoped administrator route.
        job.report(Progress {
            percent: u8::try_from(done * 100 / status.total.max(1)).unwrap_or(100),
            ..Progress::default()
        });
    }
    Ok(true)
}

/// Leave the cursor on a failed disk-full write. All other outcomes make progress.
pub(super) async fn advance(db: &Db, id: i64, result: Outcome) -> sqlx::Result<bool> {
    if result == Outcome::Failed(Reason::OutOfSpace) {
        sqlx::query("UPDATE collection_transfer SET full=1 WHERE job_id=?")
            .bind(id)
            .execute(db.write())
            .await?;
        return Ok(false);
    }
    sqlx::query(
        "UPDATE collection_transfer SET written=written+?, kept=kept+?,failed=failed+?
             WHERE job_id=?",
    )
    .bind(result == Outcome::Written)
    .bind(result == Outcome::Kept)
    .bind(matches!(result, Outcome::Failed(_)))
    .bind(id)
    .execute(db.write())
    .await?;
    Ok(true)
}
