//! A small library of synthetic tracks (synthlib) and a database, for the scan tests.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use melodico_core::db::Db;
use melodico_core::db::testing::temp_db;
use melodico_core::events::Events;
use synthlib::catalog::Tags;
use synthlib::format::{self, Tone};
use tempfile::TempDir;

pub struct Lib {
    pub root: PathBuf,
    pub db: Db,
    pub events: Events,
    _music: TempDir,
    data: TempDir,
}

impl Lib {
    pub async fn new() -> Lib {
        let (data, db) = temp_db().await;
        let music = tempfile::tempdir().unwrap();
        Lib {
            root: music.path().join("music"),
            db,
            events: Events::default(),
            _music: music,
            data,
        }
    }

    /// A FLAC track: a tone of `frequency` Hz, `seconds` long, with these tags.
    pub fn add(&self, path: &str, frequency: u32, seconds: u32, tags: &Tags) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let flac = format::by_name("flac-16-44").unwrap();
        format::encode(flac, Tone { frequency, seconds }, &path).unwrap();
        synthlib::tags::write(&path, tags, None).unwrap();
    }

    /// Rewrites the tags of `path` and moves its time on, as an editor does. The new time counts from
    /// the old one, so a scan sees a change even between two calls in the same second.
    pub fn retag(&self, path: &str, tags: &Tags) {
        let path = self.root.join(path);
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        synthlib::tags::write(&path, tags, None).unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(before + Duration::from_secs(5))
            .unwrap();
    }

    pub fn rename(&self, from: &str, to: &str) {
        let to = self.root.join(to);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(self.root.join(from), to).unwrap();
    }

    /// The data directory, with the database file.
    pub fn data_dir(&self) -> &Path {
        self.data.path()
    }

    pub fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    pub async fn scan(&self) -> melodico_scanner::Report {
        self.try_scan().await.unwrap()
    }

    pub async fn try_scan(&self) -> Result<melodico_scanner::Report, melodico_scanner::ScanError> {
        melodico_scanner::scan(&self.db, &self.events, &self.root).await
    }

    /// The id of the track at `path`.
    pub async fn id(&self, path: &str) -> i64 {
        sqlx::query_scalar("SELECT id FROM tracks WHERE path = ?")
            .bind(path)
            .fetch_one(self.db.read())
            .await
            .unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(self.db.read())
            .await
            .unwrap()
    }

    pub async fn exec(&self, sql: &'static str) {
        sqlx::query(sql).execute(self.db.write()).await.unwrap();
    }
}

pub fn tags(title: &str, artist: &str, album: &str) -> Tags {
    Tags {
        title: Some(title.to_owned()),
        artist: Some(artist.to_owned()),
        album: Some(album.to_owned()),
        ..Tags::default()
    }
}

/// Albums and artists whose counts differ from their present tracks.
pub async fn wrong_counts(lib: &Lib) -> i64 {
    lib.count(
        "SELECT (SELECT count(*) FROM albums a WHERE a.track_count <>
                    (SELECT count(*) FROM tracks t
                     WHERE t.album_id = a.id AND t.missing_since IS NULL))
              + (SELECT count(*) FROM artists r WHERE r.track_count <>
                    (SELECT count(*) FROM track_artists l JOIN tracks t ON t.id = l.track_id
                     WHERE l.artist_id = r.id AND l.role = 'primary' AND t.missing_since IS NULL))",
    )
    .await
}
