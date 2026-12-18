use super::{Rows, Section};
use sqlx::SqliteConnection;

pub(super) const PROGRESS: Section = Section {
    name: "audiobook_progress",
    tables: &["audiobook_progress"],
    rows: progress,
};

fn progress(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
            'user_id', p.user_id, 'book_id', p.book_id, 'title', b.title,
            'position_ms', p.position_ms, 'chapter_idx', p.chapter_idx,
            'started_at', p.started_at, 'updated_at', p.updated_at, 'finished', p.finished
        ) AS "row!: String"
        FROM audiobook_progress p JOIN audiobooks b ON b.id=p.book_id
        ORDER BY p.user_id,p.book_id"#
    )
    .fetch(conn)
}

pub(super) const BOOKMARKS: Section = Section {
    name: "audiobook_bookmarks",
    tables: &["audiobook_bookmarks"],
    rows: bookmarks,
};

fn bookmarks(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
            'id', m.id, 'user_id', m.user_id, 'book_id', m.book_id, 'title', b.title,
            'position_ms', m.position_ms, 'chapter_idx', m.chapter_idx,
            'note', m.note, 'created_at', m.created_at
        ) AS "row!: String"
        FROM audiobook_bookmarks m JOIN audiobooks b ON b.id=m.book_id
        ORDER BY m.user_id,m.book_id,m.position_ms,m.id"#
    )
    .fetch(conn)
}
