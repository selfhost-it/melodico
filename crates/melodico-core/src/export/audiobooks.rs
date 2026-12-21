use super::{Rows, Section};
use sqlx::SqliteConnection;

pub(super) const IMPORTS: Section = Section {
    name: "audiobook_imports",
    tables: &["audiobook_imports"],
    rows: imports,
};

/// Keep the user's choices with the provider ids needed to repeat the import.
fn imports(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
            'book_id', i.book_id, 'title', b.title, 'provider', w.provider,
            'work_id', w.provider_id, 'edition_id', e.provider_id, 'mode', i.mode,
            'use_cover', i.use_cover, 'user_id', i.user_id, 'imported_at', i.imported_at
        ) AS "row!: String"
        FROM audiobook_imports i JOIN audiobooks b ON b.id=i.book_id
        JOIN book_works w ON w.id=i.work_id
        LEFT JOIN book_editions e ON e.id=i.edition_id
        ORDER BY i.book_id"#
    )
    .fetch(conn)
}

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

pub(super) const FAVORITES: Section = Section {
    name: "audiobook_favorites",
    tables: &["audiobook_favorites"],
    rows: favorites,
};

fn favorites(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
            'user_id', f.user_id, 'book_id', f.book_id, 'title', b.title, 'created_at', f.created_at
        ) AS "row!: String"
        FROM audiobook_favorites f JOIN audiobooks b ON b.id=f.book_id
        ORDER BY f.user_id,f.book_id"#
    )
    .fetch(conn)
}

pub(super) const RATINGS: Section = Section {
    name: "audiobook_ratings",
    tables: &["audiobook_ratings"],
    rows: ratings,
};

fn ratings(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
            'user_id', r.user_id, 'book_id', r.book_id, 'title', b.title,
            'rating', r.rating, 'updated_at', r.updated_at
        ) AS "row!: String"
        FROM audiobook_ratings r JOIN audiobooks b ON b.id=r.book_id
        ORDER BY r.user_id,r.book_id"#
    )
    .fetch(conn)
}
