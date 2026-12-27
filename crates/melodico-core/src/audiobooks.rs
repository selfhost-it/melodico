//! Audiobook catalogue. Only the media handlers ever need a complete file reference.

pub mod authors;
pub mod bookmarks;
mod catalogue;
mod detail;
pub mod favorites;
mod model;
mod progress;
pub mod ratings;
mod resources;
pub mod subsonic;

pub use catalogue::list;
pub use detail::detail;
pub use model::{
    Audiobook, AudiobookChapter, AudiobookDetail, AudiobookFile, AudiobookImport, AudiobookKind,
    AudiobookPage, AudiobookQuery, AudiobookSort, AudiobookStatus,
};
pub use progress::{AudiobookPosition, AudiobookProgress, FINISH_WINDOW_MS, clear, save};
pub use resources::{cover, file};

use crate::library::Error;

// SQLite lower() is ASCII only. The pattern is literal, compiled once per query
// by SQLx, so Unicode matching still takes place before pagination and counts.
fn search_pattern(text: &str) -> String {
    format!("(?i){}", regex::escape(text))
}

async fn available(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<(), Error> {
    sqlx::query("SELECT 1 FROM audiobooks WHERE id=? AND missing_since IS NULL")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(())
}

#[cfg(test)]
mod tests;
