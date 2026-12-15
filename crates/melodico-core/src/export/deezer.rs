//! The section of the Deezer imports: each import of an album with the Deezer track each
//! file took. The values imported live in the library (`override_values`); a new server can import
//! again from these ids.

use sqlx::SqliteConnection;

use super::{Rows, Section};

pub const DEEZER_IMPORTS: Section = Section {
    name: "deezer_imports",
    tables: &["deezer_imports", "track_matches"],
    rows: deezer_imports,
};

/// An import per album, its matches inside.
fn deezer_imports(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'album_id', i.album_id, 'deezer_album_id', i.deezer_album_id, 'mode', i.mode,
              'use_cover', i.use_cover, 'user_id', i.user_id, 'imported_at', i.imported_at,
              'mapping', json(i.mapping),
              'matches', (SELECT json_group_array(json_object(
                             'track_id', m.track_id, 'deezer_track_id', m.deezer_track_id,
                             'method', m.method, 'confidence', m.confidence))
                          FROM track_matches m WHERE m.album_id = i.album_id)
           ) AS "row!: String"
           FROM deezer_imports i ORDER BY i.album_id"#
    )
    .fetch(conn)
}
