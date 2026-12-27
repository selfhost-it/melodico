//! The albums of the writes: album = folder, disc folders in their parent.

use std::collections::HashSet;

use sqlx::SqliteConnection;

use super::Writer;
use crate::folders;

impl Writer {
    /// The album of the folder `folder` (path `dir`), created if missing, titled after the
    /// folder until [`Writer::refresh`] gives it the title of its tracks.
    pub async fn album(
        &mut self,
        db: &mut SqliteConnection,
        folder: i64,
        dir: &str,
    ) -> sqlx::Result<i64> {
        if let Some(id) = self.albums.get(&folder) {
            return Ok(*id);
        }
        let found = sqlx::query_scalar!("SELECT id FROM albums WHERE folder_id = ?", folder)
            .fetch_optional(&mut *db)
            .await?;
        let id = if let Some(id) = found {
            id
        } else {
            self.albums_added += 1;
            let title = folders::title(folders::name(dir));
            let sort_title = melodico_core::search::sort_key(title);
            sqlx::query_scalar!(
                r#"INSERT INTO albums (folder_id, title, sort_title) VALUES (?, ?, ?)
                   RETURNING id AS "id!""#,
                folder,
                title,
                sort_title
            )
            .fetch_one(&mut *db)
            .await?
        };
        self.albums.insert(folder, id);
        Ok(id)
    }

    /// Gives the album `album` the folder `dir`, unless that folder has an album already.
    pub async fn move_album(
        &mut self,
        db: &mut SqliteConnection,
        album: i64,
        dir: &str,
    ) -> sqlx::Result<bool> {
        let folder = self.folder(db, dir).await?;
        let taken = sqlx::query_scalar!("SELECT id FROM albums WHERE folder_id = ?", folder)
            .fetch_optional(&mut *db)
            .await?;
        if taken.is_some() {
            return Ok(false);
        }
        sqlx::query!(
            "UPDATE albums SET folder_id = ?, updated_at = unixepoch() WHERE id = ?",
            folder,
            album
        )
        .execute(&mut *db)
        .await?;
        self.albums.retain(|_, id| *id != album);
        self.albums.insert(folder, album);
        self.touched.albums.insert(album);
        Ok(true)
    }

    /// Puts the tracks that the albums `followed` left behind when they moved into the album of their
    /// own folder. The tracks `moved` stay in their album, also if the scan then does not write them:
    /// it stops, or cannot read their files. The next scan does.
    pub async fn rehome(
        &mut self,
        db: &mut SqliteConnection,
        followed: &[i64],
        moved: &HashSet<i64>,
    ) -> sqlx::Result<()> {
        let followed = serde_json::to_string(followed).expect("album ids serialize");
        let strays = sqlx::query!(
            r#"SELECT t.id AS "id!", t.album_id, f.path AS dir, af.path AS album_dir
               FROM tracks t
               JOIN albums a ON a.id = t.album_id
               JOIN folders f ON f.id = t.folder_id
               JOIN folders af ON af.id = a.folder_id
               WHERE a.id IN (SELECT value FROM json_each(?)) AND t.folder_id != a.folder_id"#,
            followed
        )
        .fetch_all(&mut *db)
        .await?;
        for stray in strays {
            // The tracks of a disc folder are in the album of its parent.
            let dir = folders::album_dir(&stray.dir);
            if dir == stray.album_dir || moved.contains(&stray.id) {
                continue;
            }
            let folder = self.folder(db, dir).await?;
            let album = self.album(db, folder, dir).await?;
            self.touched.albums.extend([stray.album_id, album]);
            sqlx::query!(
                "UPDATE tracks SET album_id = ? WHERE id = ?",
                album,
                stray.id
            )
            .execute(&mut *db)
            .await?;
        }
        Ok(())
    }
}
