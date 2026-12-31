//! The export of the user data, for an admin: `{data_dir}/exports/melodico-export-YYYYMMDD-HHMMSS.json.gz`
//! (UTC), one JSON document written as the rows come, so memory stays flat however much data there
//! is. Format and sections: docs/export.md.

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_compression::tokio::write::GzipEncoder;
use futures_util::TryStreamExt;
use futures_util::stream::BoxStream;
use jiff::Timestamp;
use sqlx::SqliteConnection;
use tokio::io::{AsyncWriteExt, BufWriter};

use crate::db::Db;
use crate::jobs::{Job, JobFn, Progress};

mod audiobooks;
mod deezer;
mod playlists;
mod radio;
mod user_data;

/// The version of the format: it goes up when a field changes meaning or goes away.
pub const SCHEMA_VERSION: u32 = 1;

/// The rows of a section, each one JSON object.
pub type Rows<'c> = BoxStream<'c, Result<String, sqlx::Error>>;

/// A part of the export: `"name": [rows]`. SQLite builds each row
/// (`SELECT json_object(...) AS "row!" FROM ...`), so a row goes to the file as it comes.
pub struct Section {
    pub name: &'static str,
    /// The tables it covers. Each table is in a section or holds no user data (see the tests).
    pub tables: &'static [&'static str],
    pub rows: for<'c> fn(&'c mut SqliteConnection) -> Rows<'c>,
}

/// The sections, in the order of the file. Each part that stores user data adds its own: queue,
/// playlists, Deezer matches, radio stations, audiobook progress.
pub const SECTIONS: &[Section] = &[
    Section {
        name: "users",
        tables: &["users"],
        rows: users,
    },
    user_data::RATINGS,
    user_data::FAVORITES,
    user_data::DISABLED_TRACKS,
    user_data::PLAYS,
    user_data::PLAY_STATS,
    user_data::QUEUE,
    playlists::PLAYLISTS,
    user_data::PLAYLIST_PLAYS,
    deezer::DEEZER_IMPORTS,
    radio::RADIO_STATIONS,
    radio::RADIO_FAVORITES,
    radio::RADIO_HISTORY,
    audiobooks::PROGRESS,
    audiobooks::BOOKMARKS,
    audiobooks::IMPORTS,
    audiobooks::FAVORITES,
    audiobooks::RATINGS,
];

/// The users, without their password hashes.
fn users(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
               'id', id, 'username', username, 'display_name', display_name, 'email', email,
               'role', role, 'perm_overrides', json(perm_overrides), 'lib_music', lib_music,
               'lib_audiobooks', lib_audiobooks, 'lib_radio', lib_radio,
               'max_quality', max_quality, 'oidc_issuer', oidc_issuer,
               'oidc_subject', oidc_subject, 'oidc_linked_at', oidc_linked_at,
               'prefs', json(prefs), 'disabled', disabled,
               'created_at', created_at, 'last_login_at', last_login_at,
               'last_seen_at', last_seen_at
           ) AS "row!: String"
           FROM users ORDER BY id"#
    )
    .fetch(conn)
}

/// The work of the job `export`. The message of the job names the file.
pub fn job(db: Db, data_dir: &Path) -> JobFn {
    let dir = data_dir.join("exports");
    Arc::new(move |job: Job| {
        let (db, dir) = (db.clone(), dir.clone());
        Box::pin(async move {
            let file = export(&db, &dir, SECTIONS, || job.is_cancelled()).await?;
            let name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            job.report(Progress {
                percent: 100,
                message: name,
                ..Progress::default()
            });
            Ok(())
        })
    })
}

/// The newest complete export in `dir`, if any.
pub async fn latest(dir: &Path) -> io::Result<Option<PathBuf>> {
    let mut entries = match tokio::fs::read_dir(dir).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        entries => entries?,
    };
    let mut exports = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        if entry.file_name().to_str().is_some_and(is_export) {
            exports.push(entry.path());
        }
    }
    // The UTC time in the name sorts them.
    Ok(exports.into_iter().max())
}

/// Writes `sections` of `db` to a new export in `dir`, until `cancelled` turns true. The file gets
/// its name only once complete: an export that fails or stops leaves nothing that looks good, and
/// the next one deletes what a crash left.
async fn export(
    db: &Db,
    dir: &Path,
    sections: &[Section],
    cancelled: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    let at = |path: &Path, e: &dyn Error| format!("{}: {e}", path.display());
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| at(dir, &e))?;
    remove_unfinished(dir).await.map_err(|e| at(dir, &e))?;
    let now = Timestamp::now();
    let name = format!("melodico-export-{}.json.gz", now.strftime("%Y%m%d-%H%M%S"));
    let file = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    if let Err(e) = write(db, &part, now, sections, cancelled).await {
        tokio::fs::remove_file(&part).await.ok();
        return Err(at(&file, &*e));
    }
    tokio::fs::rename(&part, &file)
        .await
        .map_err(|e| at(&file, &e))?;
    crate::metrics::metrics().archived("export", &file).await;
    Ok(file)
}

async fn write(
    db: &Db,
    path: &Path,
    now: Timestamp,
    sections: &[Section],
    cancelled: impl Fn() -> bool,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let mut out = GzipEncoder::new(BufWriter::new(tokio::fs::File::create(path).await?));
    let head = format!(
        r#"{{"schema_version":{SCHEMA_VERSION},"melodico_version":"{}","exported_at":"{now}","sections":{{"#,
        env!("CARGO_PKG_VERSION")
    );
    out.write_all(head.as_bytes()).await?;
    // One read transaction: the sections agree with each other.
    let mut tx = db.read().begin().await?;
    for (i, section) in sections.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        out.write_all(format!(r#"{comma}"{}":["#, section.name).as_bytes())
            .await?;
        let mut rows = (section.rows)(&mut tx);
        let mut first = true;
        while let Some(row) = rows.try_next().await? {
            // Each row: a stop does not wait for the whole export, and frees the connection.
            if cancelled() {
                return Err("cancelled".into());
            }
            if !first {
                out.write_all(b",").await?;
            }
            first = false;
            out.write_all(row.as_bytes()).await?;
        }
        out.write_all(b"]").await?;
    }
    tx.commit().await?;
    out.write_all(b"}}\n").await?;
    out.shutdown().await?;
    out.into_inner().into_inner().sync_all().await?;
    Ok(())
}

/// Deletes the exports in `dir` that a crash left unfinished.
async fn remove_unfinished(dir: &Path) -> io::Result<()> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        let unfinished = name.to_str().and_then(|name| name.strip_suffix(".part"));
        if unfinished.is_some_and(is_export) {
            tokio::fs::remove_file(entry.path()).await?;
        }
    }
    Ok(())
}

/// True for `melodico-export-YYYYMMDD-HHMMSS.json.gz`.
fn is_export(name: &str) -> bool {
    name.strip_prefix("melodico-export-")
        .and_then(|name| name.strip_suffix(".json.gz"))
        .is_some_and(|stamp| {
            stamp.len() == 15 && jiff::civil::DateTime::strptime("%Y%m%d-%H%M%S", stamp).is_ok()
        })
}

#[cfg(test)]
mod tests;
