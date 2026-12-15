//! Search of the library: albums, artists, tracks and playlists whose name holds the query,
//! whatever the case and the accents. See docs/search.md.
//!
//! Migration `0012_search` keeps one row per item in `search_items`, through triggers on the library
//! tables, and indexes its names in `search_fts` (FTS5, trigram tokenizer). [`sync`] folds the
//! names that changed: the queries of 1 or 2 characters read them, and the index holds them in
//! place of the names as written, so a query folded the same way finds them.

use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::db::Db;

mod found;

pub use found::{Album, Artist, Found, Playlist, Track, find};

/// What a search finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Album,
    Artist,
    Track,
    Playlist,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Album, Kind::Artist, Kind::Track, Kind::Playlist];

    /// The name in the API and in `search_items.kind`.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Album => "album",
            Kind::Artist => "artist",
            Kind::Track => "track",
            Kind::Playlist => "playlist",
        }
    }
}

/// How a name matches a query, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    /// The whole name.
    Exact,
    /// The start of the name.
    Prefix,
    /// Somewhere else in the name.
    Substring,
}

/// An item that matches a query: the id of the album, artist, track or playlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub id: i64,
    pub how: Match,
}

/// `text` as search compares it: lower case, compatibility forms and diacritics folded ("É" is
/// "e"), runs of white space as one space.
pub fn fold(text: &str) -> String {
    let folded: String = text
        .to_lowercase()
        .nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The key by which the lists sort `name`: folded as search folds it, so "Élodie" sorts
/// under "e"; a name that does not start with a letter from a to z gets a leading `#`, so it sorts
/// first, where the alphabetical index of the web app puts it.
pub fn sort_key(name: &str) -> String {
    let folded = fold(name);
    if folded.starts_with(|c: char| c.is_ascii_lowercase()) {
        folded
    } else {
        format!("#{folded}")
    }
}

/// Folds the names that changed since the last call. Call it after writing albums, artists,
/// tracks or playlists, in the same transaction: until then, queries of 1 or 2 characters do not
/// find the new names.
pub async fn sync(db: &mut SqliteConnection) -> sqlx::Result<()> {
    let rows = sqlx::query!("SELECT id, text FROM search_items WHERE norm IS NULL")
        .fetch_all(&mut *db)
        .await?;
    for row in rows {
        let norm = fold(&row.text);
        sqlx::query!(
            "UPDATE search_items SET norm = ? WHERE id = ?",
            norm,
            row.id
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// The items of `kind` whose name holds `query`: from 3 characters on, anywhere in the name (the
/// trigram index); with 1 or 2 characters, at its start (the index of `norm`). Nothing for an
/// empty query. In no order.
pub async fn matches(db: &Db, kind: Kind, query: &str) -> sqlx::Result<Vec<Hit>> {
    let mut q = QueryBuilder::new("");
    if !push_hits(&mut q, kind, query) {
        return Ok(Vec::new());
    }
    let rows: Vec<(i64, i64)> = q.build_query_as().fetch_all(db.read()).await?;
    let hits = rows.into_iter().map(|(id, how)| {
        let how = match how {
            0 => Match::Exact,
            1 => Match::Prefix,
            _ => Match::Substring,
        };
        Hit { id, how }
    });
    Ok(hits.collect())
}

/// Adds the query of [`matches`], with the columns `id` and `how` (0 for an exact match, 1 a
/// prefix, 2 a substring), to use inside another query. Adds nothing, and is false, for an empty
/// query.
pub(crate) fn push_hits(q: &mut QueryBuilder<Sqlite>, kind: Kind, query: &str) -> bool {
    let query = fold(query);
    if query.is_empty() {
        return false;
    }
    // Every name that starts with `query` sorts from `query` up to `query` and the last code point.
    let end = format!("{query}\u{10FFFF}");
    q.push("SELECT s.ref_id AS id, CASE WHEN s.norm = ")
        .push_bind(query.clone())
        .push(" THEN 0 WHEN s.norm >= ")
        .push_bind(query.clone())
        .push(" AND s.norm < ")
        .push_bind(end.clone())
        .push(" THEN 1 ELSE 2 END AS how FROM search_items s WHERE s.kind = ")
        .push_bind(kind.as_str());
    if query.chars().count() >= 3 {
        // One phrase in the column `text`: its trigrams in a row, that is a substring.
        let phrase = format!("text : \"{}\"", query.replace('"', "\"\""));
        q.push(" AND s.id IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ")
            .push_bind(phrase)
            .push(")");
    } else {
        q.push(" AND s.norm >= ")
            .push_bind(query)
            .push(" AND s.norm < ")
            .push_bind(end);
    }
    true
}

#[cfg(test)]
mod tests;
