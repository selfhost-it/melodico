//! The writes of a scan: tracks with their folder and album. A file goes to the album
//! of its folder (album = folder); a changed or moved track keeps its id and its
//! imported values (`override_values`).

use melodico_core::metrics::Sql;
use std::collections::{BTreeSet, HashMap};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use sqlx::SqliteConnection;

use crate::credits::{self, Credits};
use crate::imports;
use crate::links::{self, Ids};
use crate::refresh::{self, Touched};
use crate::tags::Read;
use crate::walk::Found;
use crate::{folders, genres};

/// A file read and ready to write: a track that changed or moved (its id), or a new one.
#[derive(Debug)]
pub struct Ready {
    pub id: Option<i64>,
    pub file: Found,
    pub fingerprint: String,
    pub read: Read,
}

/// The folder of a path relative to the music folder: `""` for a file at the top.
pub fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Writes tracks, folders and albums, and remembers the ids of folders and albums for the scan.
pub struct Writer {
    root: PathBuf,
    folders: HashMap<String, i64>,
    /// Album id by folder id.
    albums: HashMap<i64, i64>,
    artists: Ids,
    genres: Ids,
    /// What the writes changed, for [`Writer::refresh`].
    touched: Touched,
    /// Albums created so far.
    pub albums_added: usize,
    /// Every album refreshed, for their covers.
    refreshed: BTreeSet<i64>,
}

/// Invalidate in the same transaction, even if a scan stops before document import.
pub(crate) async fn invalidate_documents(
    db: &mut SqliteConnection,
    albums: &BTreeSet<i64>,
) -> sqlx::Result<()> {
    if !albums.is_empty() {
        let ids = serde_json::json!(albums).to_string();
        sqlx::query!(
            "UPDATE album_documents SET stamp = NULL WHERE stamp IS NOT NULL
                 AND album_id IN (SELECT value FROM json_each(?))",
            ids
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

impl Writer {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            folders: HashMap::new(),
            albums: HashMap::new(),
            artists: Ids::default(),
            genres: Ids::default(),
            touched: Touched::default(),
            albums_added: 0,
            refreshed: BTreeSet::new(),
        }
    }

    /// The music folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Marks touched the albums, artists and genres of the tracks `ids`, which went missing.
    pub async fn touch_tracks(
        &mut self,
        db: &mut SqliteConnection,
        ids: &[i64],
    ) -> sqlx::Result<()> {
        refresh::touch_tracks(db, ids, &mut self.touched).await
    }

    /// Brings up to date what the writes since the last call touched: names and aggregates of
    /// albums, artists and genres, and deletes those left orphan, then the search index.
    /// Call it before the transaction commits.
    pub async fn refresh(&mut self, db: &mut SqliteConnection) -> sqlx::Result<()> {
        invalidate_documents(db, &self.touched.albums).await?;
        self.refreshed.extend(&self.touched.albums);
        refresh::refresh(db, &mut self.touched, &mut self.artists, &mut self.genres).await?;
        melodico_core::search::sync(db).await
    }

    /// The albums refreshed since the last call.
    pub fn take_refreshed(&mut self) -> BTreeSet<i64> {
        std::mem::take(&mut self.refreshed)
    }

    /// Deletes every artist and genre left without references. Call it after a purge.
    pub async fn sweep(&mut self, db: &mut SqliteConnection) -> sqlx::Result<()> {
        refresh::sweep(db, &mut self.artists, &mut self.genres).await
    }

    /// Inserts or updates the track of `ready`; a track that was missing is present again.
    pub async fn track(&mut self, db: &mut SqliteConnection, ready: &Ready) -> sqlx::Result<()> {
        let dir = dir_of(&ready.file.path);
        let _operation = Sql::ScanWrite.operation();
        let (folder, album) = self.place(db, dir).await?;
        let (read, file) = (&ready.read, &ready.file);
        let (tags, audio) = (&read.tags, &read.audio);
        let size = i64::try_from(file.size).unwrap_or(i64::MAX);
        let disc = tags.disc.or_else(|| folders::disc_of(dir)).map(i64::from);
        let track = tags.track.map(i64::from);
        let credits = credits::credits(&tags.artists, &read.title);
        let title = &credits.title;
        let sort_title = melodico_core::search::sort_key(title);
        let bitrate = audio.bitrate.map(i64::from);
        let sample_rate = audio.sample_rate.map(i64::from);
        let bit_depth = audio.bit_depth.map(i64::from);
        let channels = audio.channels.map(i64::from);
        let (lossless, hires) = (audio.is_lossless(), audio.is_hires());
        let file_tags = serde_json::to_string(tags).unwrap_or_else(|_| "{}".to_owned());
        let Some(id) = ready.id else {
            let id = Sql::ScanWrite.query(sqlx::query_scalar!(
                r#"INSERT INTO tracks (album_id, folder_id, path, file_size, file_mtime, fingerprint,
                                     disc_no, track_no, title, sort_title, duration_ms, bitrate,
                                     sample_rate, bit_depth, channels, codec, container,
                                     is_lossless, is_hires, year, file_tags)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 RETURNING id AS "id!""#,
                album,
                folder,
                file.path,
                size,
                file.mtime,
                ready.fingerprint,
                disc,
                track,
                title,
                sort_title,
                audio.duration_ms,
                bitrate,
                sample_rate,
                bit_depth,
                channels,
                audio.codec,
                audio.container,
                lossless,
                hires,
                tags.year,
                file_tags
            )
            .fetch_one(&mut *db))
            .await?;
            return self.link(db, id, true, &credits, &tags.genres).await;
        };
        let old_album = sqlx::query_scalar!("SELECT album_id FROM tracks WHERE id = ?", id)
            .fetch_one(&mut *db)
            .await?;
        self.touched.albums.insert(old_album);
        crate::lyrics::rebind(db, id, &ready.fingerprint, &file_tags, &file.path).await?;
        Sql::ScanWrite.query(sqlx::query!(
            "UPDATE tracks SET
                album_id = ?, folder_id = ?, path = ?, file_size = ?, file_mtime = ?,
                fingerprint = ?,
                disc_no = coalesce(json_extract(override_values, '$.disc_no'), ?),
                track_no = coalesce(json_extract(override_values, '$.track_no'), ?),
                title = coalesce(json_extract(override_values, '$.title'), ?),
                sort_title = coalesce(json_extract(override_values, '$.sort_title'), ?),
                duration_ms = ?, bitrate = ?, sample_rate = ?, bit_depth = ?, channels = ?,
                codec = ?, container = ?, is_lossless = ?, is_hires = ?,
                year = coalesce(json_extract(override_values, '$.year'), ?),
                has_embedded_cover = 0, file_tags = ?, updated_at = unixepoch(), missing_since = NULL
             WHERE id = ?",
            album,
            folder,
            file.path,
            size,
            file.mtime,
            ready.fingerprint,
            disc,
            track,
            title,
            sort_title,
            audio.duration_ms,
            bitrate,
            sample_rate,
            bit_depth,
            channels,
            audio.codec,
            audio.container,
            lossless,
            hires,
            tags.year,
            file_tags,
            id
        )
        .execute(&mut *db))
        .await?;
        self.link(db, id, false, &credits, &tags.genres).await
    }

    /// Replaces the artists and genres of the track `id`; a `new` track has none.
    async fn link(
        &mut self,
        db: &mut SqliteConnection,
        id: i64,
        new: bool,
        credits: &Credits,
        genres: &[String],
    ) -> sqlx::Result<()> {
        let touched = &mut self.touched;
        // The artists of a Deezer import stay while the file changes.
        let own = if new {
            None
        } else {
            imports::own_artists(db, id).await?
        };
        let own = own.map(|artists| imports::credits_of(&artists));
        links::set_artists(
            db,
            &mut self.artists,
            id,
            new,
            own.as_ref().unwrap_or(credits),
            &mut touched.artists,
        )
        .await?;
        let genres = genres::split(genres);
        links::set_genres(db, &mut self.genres, id, new, &genres, &mut touched.genres).await
    }

    /// The folder and the album of the files in `dir`, created if missing.
    async fn place(&mut self, db: &mut SqliteConnection, dir: &str) -> sqlx::Result<(i64, i64)> {
        let folder = self.folder(db, dir).await?;
        let album_dir = folders::album_dir(dir);
        let album_folder = self.folder(db, album_dir).await?;
        let album = self.album(db, album_folder, album_dir).await?;
        self.touched.albums.insert(album);
        Ok((folder, album))
    }

    /// The id of the folder `dir`, created with its parents if missing.
    pub async fn folder(&mut self, db: &mut SqliteConnection, dir: &str) -> sqlx::Result<i64> {
        if let Some(id) = self.folders.get(dir) {
            return Ok(*id);
        }
        let mut parent = None;
        // "A", then "A/B", then "A/B/C"; just "" for the music folder itself.
        let ends = dir.match_indices('/').map(|(at, _)| at);
        for end in ends.chain([dir.len()]) {
            let path = &dir[..end];
            if let Some(id) = self.folders.get(path) {
                parent = Some(*id);
                continue;
            }
            let found = sqlx::query_scalar!("SELECT id FROM folders WHERE path = ?", path)
                .fetch_optional(&mut *db)
                .await?;
            let id = if let Some(id) = found {
                id
            } else {
                let name = path.rsplit('/').next().unwrap_or_default();
                let mtime = std::fs::metadata(self.root.join(path)).map_or(0, |m| m.mtime());
                sqlx::query_scalar!(
                    "INSERT INTO folders (path, parent_id, name, mtime) VALUES (?, ?, ?, ?)
                     RETURNING id",
                    path,
                    parent,
                    name,
                    mtime
                )
                .fetch_one(&mut *db)
                .await?
            };
            self.folders.insert(path.to_owned(), id);
            parent = Some(id);
        }
        Ok(parent.unwrap_or_default())
    }
}

mod albums;
