//! What the library knows of the entries of a folder of the music folder: the album of
//! a folder, the size, count and duration of the audio below a folder and the tracks of the files. The listing of the
//! folder itself reads the disk (`melodico-server`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::Error;
use crate::db::Db;

/// The album a folder is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AlbumLink {
    pub id: i64,
    pub title: String,
}

/// A subfolder, as the library knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderStats {
    /// The album the folder is.
    pub album_id: Option<i64>,
    /// The bytes of the present tracks below the folder.
    pub size: i64,
    /// The present tracks below the folder.
    pub tracks: i64,
    /// Their milliseconds.
    pub duration_ms: i64,
    /// Whether a present track below the folder is untagged.
    pub untagged: bool,
}

/// The tags the scan read from a file (`tracks.file_tags`), for the "Metadati" panel of the
/// Folders page: a tag the file does not have is `null` or empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default)]
pub struct FileTags {
    pub title: Option<String>,
    /// The main artist first.
    pub artists: Vec<String>,
    pub album_artists: Vec<String>,
    pub album: Option<String>,
    pub track: Option<u32>,
    pub track_total: Option<u32>,
    pub disc: Option<u32>,
    pub disc_total: Option<u32>,
    pub year: Option<i32>,
    /// The date as written: `2021`, `2021-03-05`…
    pub date: Option<String>,
    pub genres: Vec<String>,
    pub compilation: bool,
}

/// An audio file the library knows as a present track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackLink {
    pub id: i64,
    pub duration_ms: i64,
    /// The file has no title tag: the title of the track comes from the name of the file.
    pub untagged: bool,
    /// The tags read from the file.
    pub tags: FileTags,
}

/// What the library knows of a folder and its entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The album the folder is.
    pub album: Option<AlbumLink>,
    /// The subfolders the library knows, by name.
    pub folders: HashMap<String, FolderStats>,
    /// The audio files, by path.
    pub tracks: HashMap<String, TrackLink>,
}

/// What the library knows of the folder `path` (relative to the music folder, empty for the music
/// folder), its subfolders and its audio files `files` (their paths).
pub async fn known(db: &Db, path: &str, files: &[String]) -> Result<Known, Error> {
    let album = sqlx::query_as!(
        AlbumLink,
        r#"SELECT al.id AS "id!", al.title FROM albums AS al JOIN folders AS f ON f.id = al.folder_id
           WHERE f.path = ? AND al.track_count > 0"#,
        path
    )
    .fetch_optional(db.read())
    .await?;
    // Below the folder: the paths from "folder/" to "folder0", "0" following "/"; every path below
    // the music folder.
    let (from, to) = if path.is_empty() {
        (String::new(), None)
    } else {
        (format!("{path}/"), Some(format!("{path}0")))
    };
    let sizes = sqlx::query!(
        r#"SELECT substr(substr(t.path, length(?1) + 1), 1,
                         instr(substr(t.path, length(?1) + 1), '/') - 1) AS "name!: String",
                  sum(t.file_size) AS "size!: i64", count(*) AS "tracks!: i64",
                  sum(t.duration_ms) AS "duration_ms!: i64",
                  max(json_extract(t.file_tags, '$.title') IS NULL) AS "untagged!: bool"
           FROM tracks AS t
           WHERE t.path >= ?1 AND (?2 IS NULL OR t.path < ?2) AND t.missing_since IS NULL
             AND instr(substr(t.path, length(?1) + 1), '/') > 0
           GROUP BY 1"#,
        from,
        to
    )
    .fetch_all(db.read())
    .await?;
    let mut folders: HashMap<String, FolderStats> = sizes
        .into_iter()
        .map(|r| {
            let stats = FolderStats {
                album_id: None,
                size: r.size,
                tracks: r.tracks,
                duration_ms: r.duration_ms,
                untagged: r.untagged,
            };
            (r.name, stats)
        })
        .collect();
    let albums = sqlx::query!(
        r#"SELECT substr(f.path, length(?1) + 1) AS "name!: String", al.id AS "id!"
           FROM folders AS f JOIN albums AS al ON al.folder_id = f.id
           WHERE f.path >= ?1 AND (?2 IS NULL OR f.path < ?2) AND length(f.path) > length(?1)
             AND instr(substr(f.path, length(?1) + 1), '/') = 0 AND al.track_count > 0"#,
        from,
        to
    )
    .fetch_all(db.read())
    .await?;
    for album in albums {
        folders.entry(album.name).or_default().album_id = Some(album.id);
    }
    let paths = serde_json::to_string(files).expect("paths serialize");
    let rows = sqlx::query!(
        r#"SELECT path, id AS "id!", duration_ms,
                  json_extract(file_tags, '$.title') IS NULL AS "untagged!: bool", file_tags
           FROM tracks
           WHERE path IN (SELECT value FROM json_each(?)) AND missing_since IS NULL"#,
        paths
    )
    .fetch_all(db.read())
    .await?;
    let tracks = rows
        .into_iter()
        .map(|r| {
            let link = TrackLink {
                id: r.id,
                duration_ms: r.duration_ms,
                untagged: r.untagged,
                // The scan writes the column from its own tags: a value it cannot read is no tag.
                tags: serde_json::from_str(&r.file_tags).unwrap_or_default(),
            };
            (r.path, link)
        })
        .collect();
    Ok(Known {
        album,
        folders,
        tracks,
    })
}

/// Indexed audiobook files among the paths listed inside the audiobook root.
#[derive(Debug, Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct FolderBookFile {
    pub name: String,
    pub book_id: i64,
    pub title: String,
    pub duration_ms: i64,
}

/// Paths are relative to the audiobook root. Match them exactly, including case and punctuation.
pub async fn book_files(db: &Db, paths: &[String]) -> Result<Vec<FolderBookFile>, Error> {
    let paths = serde_json::to_string(paths).expect("paths serialize");
    let mut files = sqlx::query_as::<_, FolderBookFile>(
        "SELECT f.path AS name, f.book_id, b.title, f.duration_ms
         FROM audiobook_files f JOIN audiobooks b ON b.id = f.book_id
         WHERE b.missing_since IS NULL AND f.path IN (SELECT value FROM json_each(?))
         ORDER BY f.path COLLATE NOCASE",
    )
    .bind(paths)
    .fetch_all(db.read())
    .await?;
    for file in &mut files {
        if let Some((_, name)) = file.name.rsplit_once('/') {
            file.name = name.to_owned();
        }
    }
    Ok(files)
}
