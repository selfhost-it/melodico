//! The section of the playlists: each with its tracks in order, named by id and by path,
//! so another server can find them.

use sqlx::SqliteConnection;

use super::{Rows, Section};

pub const PLAYLISTS: Section = Section {
    name: "playlists",
    tables: &["playlists", "playlist_tracks", "playlist_covers"],
    rows: playlists,
};

/// The playlists, each with `tracks`: `track_id`, `path` (null for a track gone from the library)
/// and `added_at`, by position.
fn playlists(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'id', p.id, 'owner_id', p.owner_id, 'name', p.name, 'description', p.description,
              'kind', p.kind, 'shared', p.shared, 'cover_kind', p.cover_kind,
              'cover_ref', p.cover_ref, 'cover_hash', p.cover_hash, 'rules', json(p.rules),
              'sort', p.sort, 'limit_n', p.limit_n, 'created_at', p.created_at,
              'updated_at', p.updated_at, 'cover_id', p.cover_id,
              'covers', json((SELECT json_group_array(json_object(
                   'id', c.id, 'playlist_id', c.playlist_id, 'user_id', c.user_id,
                   'source', c.source, 'file', c.file, 'hash', c.hash,
                   'description', c.description, 'prompt', c.prompt, 'provider', c.provider,
                   'model', c.model, 'original_name', c.original_name, 'created_at', c.created_at))
                   FROM (SELECT * FROM playlist_covers WHERE playlist_id=p.id
                         ORDER BY created_at, id) AS c)),
              'tracks', json((SELECT json_group_array(json_object(
                             'track_id', e.track_id, 'path', e.path, 'added_at', e.added_at))
                         FROM (SELECT pt.track_id, t.path, pt.added_at FROM playlist_tracks AS pt
                               LEFT JOIN tracks AS t ON t.id = pt.track_id
                               WHERE pt.playlist_id = p.id ORDER BY pt.position) AS e))
           ) AS "row!: String"
           FROM playlists AS p ORDER BY p.id"#
    )
    .fetch(conn)
}
