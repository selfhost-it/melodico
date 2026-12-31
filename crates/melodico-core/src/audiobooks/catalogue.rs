//! One card projection for the list and the detail, with shared filters for page and count.
use crate::metrics::Sql;
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, sqlite::SqliteRow};

use super::{
    Audiobook, AudiobookKind, AudiobookPage, AudiobookProgress, AudiobookQuery, AudiobookSort,
    AudiobookStatus, search_pattern,
};
use crate::{color, db::Db, library::Error};

fn book(row: &SqliteRow) -> Result<Audiobook, Error> {
    let progress = if row.try_get::<Option<i64>, _>("position_ms")?.is_some() {
        Some(sqlx::FromRow::from_row(row)?)
    } else {
        None
    };
    let status = match progress {
        None => AudiobookStatus::NotStarted,
        Some(AudiobookProgress { finished: true, .. }) => AudiobookStatus::Finished,
        Some(_) => AudiobookStatus::InProgress,
    };
    let dominant_color: Option<String> = row.try_get("dominant_color")?;
    Ok(Audiobook {
        id: row.try_get("id")?,
        title: row.try_get("title")?,
        authors: serde_json::from_str(row.try_get("authors")?).unwrap_or_default(),
        author_ids: serde_json::from_str(row.try_get("author_ids")?).unwrap_or_default(),
        narrators: serde_json::from_str(row.try_get("narrators")?).unwrap_or_default(),
        series: row.try_get("series")?,
        series_index: row.try_get("series_index")?,
        year: row.try_get("year")?,
        genre: row.try_get("genre")?,
        description: row.try_get("description")?,
        cover_hash: row.try_get("cover_hash")?,
        ambient_color: dominant_color.as_deref().and_then(color::ambient_hex),
        dominant_color,
        format_summary: row.try_get("format_summary")?,
        kind: match row.try_get("kind")? {
            "m4b" => AudiobookKind::M4b,
            _ => AudiobookKind::Files,
        },
        added_at: row.try_get("added_at")?,
        duration_ms: row.try_get("duration_ms")?,
        chapter_count: row.try_get("chapter_count")?,
        favorite: row.try_get("favorite")?,
        rating: row.try_get("rating")?,
        status,
        progress,
    })
}

const COLUMNS: &str = "SELECT b.id,b.title,b.authors,b.narrators,b.series,b.series_index,
    b.year,b.genre,b.description,
    coalesce(json_extract(b.override_values,'$.cover_hash'),b.cover_hash) AS cover_hash,
    CASE WHEN json_extract(b.override_values,'$.cover_hash') IS NOT NULL
         THEN json_extract(b.override_values,'$.dominant_color')
         ELSE b.dominant_color END AS dominant_color,
    b.format_summary,b.kind,b.added_at,b.duration_ms,
    (SELECT json_group_array(a.id ORDER BY j.key) FROM json_each(b.authors) AS j
     JOIN audiobook_authors AS a ON a.name = j.value) AS author_ids,
    (SELECT count(*) FROM audiobook_chapters c WHERE c.book_id=b.id) AS chapter_count,
    p.chapter_idx,min(p.position_ms,b.duration_ms) AS position_ms,p.started_at,p.updated_at,p.finished";

fn cards(user: i64) -> QueryBuilder<Sqlite> {
    let mut sql = QueryBuilder::new(COLUMNS);
    sql.push(", EXISTS(SELECT 1 FROM audiobook_favorites f WHERE f.book_id=b.id AND f.user_id=")
        .push_bind(user)
        .push(") AS favorite")
        .push(", (SELECT r.rating FROM audiobook_ratings r WHERE r.book_id=b.id AND r.user_id=")
        .push_bind(user)
        .push(") AS rating");
    sql
}

fn select(
    mut sql: QueryBuilder<Sqlite>,
    user: i64,
    query: &AudiobookQuery,
) -> QueryBuilder<Sqlite> {
    sql.push(" FROM audiobooks b LEFT JOIN audiobook_progress p ON p.book_id=b.id AND p.user_id=")
        .push_bind(user)
        .push(" WHERE b.missing_since IS NULL");
    if let Some(status) = query.status {
        sql.push(match status {
            AudiobookStatus::NotStarted => " AND p.book_id IS NULL",
            AudiobookStatus::InProgress => " AND p.finished=0",
            AudiobookStatus::Finished => " AND p.finished=1",
        });
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push(
            " AND (b.title || ' ' || b.authors || ' ' || b.narrators ||
            ' ' || coalesce(b.series,'') || ' ' || coalesce(b.genre,'')) REGEXP ",
        )
        .push_bind(search_pattern(q));
    }
    if let Some(name) = &query.narrator {
        sql.push(" AND EXISTS (SELECT 1 FROM json_each(b.narrators) WHERE value=")
            .push_bind(name.clone())
            .push(")");
    }
    if let Some(id) = query.author_id {
        sql.push(
            " AND EXISTS (SELECT 1 FROM audiobook_authors a JOIN json_each(b.authors) j
                 ON a.name=j.value WHERE a.id=",
        )
        .push_bind(id)
        .push(")");
    }
    if let Some(id) = query.related_to {
        // Match the exact series and first stable credit ID used by cards. EXISTS keeps each
        // book once even when it matches both branches or repeats a credit.
        sql.push(
            " AND (b.series=(SELECT nullif(series,'') FROM audiobooks
                 WHERE missing_since IS NULL AND id=",
        )
        .push_bind(id)
        .push(
            ") OR EXISTS (SELECT 1 FROM json_each(b.authors) j
                  JOIN audiobook_authors a ON a.name=j.value
                  WHERE a.id=(SELECT first.id FROM audiobooks source
                    JOIN json_each(source.authors) credit
                    JOIN audiobook_authors first ON first.name=credit.value
                    WHERE source.missing_since IS NULL AND source.id=",
        )
        .push_bind(id)
        .push(" ORDER BY credit.key LIMIT 1)))");
    }
    sql
}

pub async fn list(db: &Db, user: i64, query: &AudiobookQuery) -> Result<AudiobookPage, Error> {
    let limit = query.limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(Error::Invalid("limit must be between 1 and 200"));
    }
    let _operation = Sql::Books.operation();
    let mut tx = db.read().begin().await?;
    let total = Sql::Books
        .query(
            select(QueryBuilder::new("SELECT count(*)"), user, query)
                .build_query_scalar()
                .fetch_one(&mut *tx),
        )
        .await?;
    let mut sql = select(cards(user), user, query);
    sql.push(" ORDER BY ")
        .push(match query.sort.unwrap_or_default() {
            AudiobookSort::Title => "b.title COLLATE NOCASE",
            AudiobookSort::Author => {
                "json_extract(b.authors,'$[0]') COLLATE NOCASE,b.title COLLATE NOCASE"
            }
            AudiobookSort::Recent => "p.updated_at DESC,p.rowid DESC",
            AudiobookSort::Added => "b.added_at DESC",
            AudiobookSort::Duration => "b.duration_ms DESC",
            // Within each group, preserve Recent (including same-second writes) or Added.
            AudiobookSort::Home => {
                "CASE p.finished WHEN 0 THEN 0 WHEN 1 THEN 2 ELSE 1 END,
                 coalesce(p.updated_at,b.added_at) DESC,p.rowid DESC"
            }
        })
        .push(",b.id LIMIT ")
        .push_bind(i64::from(limit))
        .push(" OFFSET ")
        .push_bind(i64::from(query.offset.unwrap_or_default()));
    let rows = Sql::Books.query(sql.build().fetch_all(&mut *tx)).await?;
    let items = rows.iter().map(book).collect::<Result<_, _>>()?;
    Ok(AudiobookPage { items, total })
}

pub(super) async fn card(
    conn: &mut SqliteConnection,
    user: i64,
    id: i64,
) -> Result<Audiobook, Error> {
    let row = select(cards(user), user, &AudiobookQuery::default())
        .push(" AND b.id=")
        .push_bind(id)
        .build()
        .fetch_optional(conn)
        .await?
        .ok_or(Error::NotFound)?;
    book(&row)
}
