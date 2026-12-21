//! Uploaded and generated images saved independently of the active cover.
use super::{CoverFile, Error, cover_owned};
use crate::db::Db;

#[derive(Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[schema(as = PlaylistCoverImage)]
pub struct CoverImage {
    pub id: i64,
    /// `upload` or `ai`.
    pub source: String,
    pub hash: String,
    pub created_at: i64,
    pub description: Option<String>,
    pub name: Option<String>,
}

pub struct NewCover<'a> {
    pub source: &'a str,
    pub file: &'a CoverFile,
    pub description: Option<&'a str>,
    pub prompt: Option<&'a str>,
    pub provider: Option<&'a str>,
    pub model: Option<&'a str>,
    pub original_name: Option<&'a str>,
}

impl<'a> NewCover<'a> {
    pub fn upload(file: &'a CoverFile, original_name: Option<&'a str>) -> Self {
        Self {
            source: "upload",
            file,
            description: None,
            prompt: None,
            provider: None,
            model: None,
            original_name,
        }
    }
}

pub struct Panel {
    pub cover_id: Option<i64>,
    pub cover_kind: String,
    pub albums: Vec<super::AlbumCover>,
    pub images: Vec<CoverImage>,
}

/// Read the active cover and history in the same snapshot.
pub async fn list(db: &Db, user: i64, admin: bool, id: i64) -> Result<Panel, Error> {
    let mut tx = db.read().begin().await?;
    let playlist = cover_owned(&mut tx, user, admin, id).await?;
    let images = history(&mut tx, id).await?;
    tx.commit().await?;
    let albums = super::album_covers(db, id, playlist.owner, playlist.smart).await?;
    Ok(Panel {
        cover_id: playlist.cover_id,
        cover_kind: playlist.cover_kind,
        images,
        albums,
    })
}

async fn history(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<Vec<CoverImage>, Error> {
    Ok(sqlx::query_as!(
        CoverImage,
        "SELECT id,source,hash,created_at,description,original_name AS name
        FROM playlist_covers WHERE playlist_id=? ORDER BY created_at DESC,id DESC",
        id
    )
    .fetch_all(conn)
    .await?)
}

pub async fn add(
    db: &Db,
    user: i64,
    admin: bool,
    id: i64,
    c: &NewCover<'_>,
) -> Result<CoverImage, Error> {
    let mut tx = db.begin_write().await?;
    cover_owned(&mut tx, user, admin, id).await?;
    let row = sqlx::query_as!(
        CoverImage,
        r#"INSERT INTO playlist_covers
        (playlist_id,user_id,source,file,hash,description,prompt,provider,model,original_name)
        VALUES (?,?,?,?,?,?,?,?,?,?)
        RETURNING id AS "id!",source,hash,created_at AS "created_at!",description,original_name AS name"#,
        id,
        user,
        c.source,
        c.file.reference,
        c.file.hash,
        c.description,
        c.prompt,
        c.provider,
        c.model,
        c.original_name
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row)
}

pub async fn file(
    db: &Db,
    user: i64,
    admin: bool,
    id: i64,
    image: i64,
) -> Result<CoverFile, Error> {
    let mut tx = db.read().begin().await?;
    cover_owned(&mut tx, user, admin, id).await?;
    let file = sqlx::query_as!(
        CoverFile,
        "SELECT file AS reference,hash FROM playlist_covers WHERE playlist_id=? AND id=?",
        id,
        image
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    tx.commit().await?;
    Ok(file)
}

pub async fn delete(db: &Db, user: i64, admin: bool, id: i64, image: i64) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    let p = cover_owned(&mut tx, user, admin, id).await?;
    if p.cover_id == Some(image) {
        return Err(Error::InUse);
    }
    let result = sqlx::query!(
        "DELETE FROM playlist_covers WHERE playlist_id=? AND id=?",
        id,
        image
    )
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests;
