//! The sections of the per-user library data: ratings, favorites, disabled tracks,
//! listens and the play queue. Rows name what they refer to by id and by path (tracks,
//! album folders) or name (artists), so the data can follow the music to another server.

use sqlx::SqliteConnection;

use super::{Rows, Section};

pub const RATINGS: Section = Section {
    name: "ratings",
    tables: &["ratings"],
    rows: ratings,
};

pub const FAVORITES: Section = Section {
    name: "favorites",
    tables: &["favorites"],
    rows: favorites,
};

pub const DISABLED_TRACKS: Section = Section {
    name: "disabled_tracks",
    tables: &["disabled_tracks"],
    rows: disabled_tracks,
};

pub const PLAYS: Section = Section {
    name: "plays",
    tables: &["plays"],
    rows: plays,
};

pub const PLAYLIST_PLAYS: Section = Section {
    name: "playlist_plays",
    tables: &["playlist_plays"],
    rows: playlist_plays,
};

pub const QUEUE: Section = Section {
    name: "queue",
    tables: &["play_queue"],
    rows: queue,
};

pub const PLAY_STATS: Section = Section {
    name: "play_stats",
    tables: &["play_stats"],
    rows: play_stats,
};

fn ratings(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', user_id, 'kind', kind, 'id', ref_id,
              'ref', CASE kind
                WHEN 'track' THEN (SELECT path FROM tracks WHERE id = ref_id)
                WHEN 'album' THEN (SELECT f.path FROM albums AS a JOIN folders AS f ON f.id = a.folder_id
                                   WHERE a.id = ref_id)
                ELSE (SELECT name FROM artists WHERE id = ref_id)
              END,
              'rating', rating, 'updated_at', updated_at) AS "row!: String"
           FROM ratings"#
    )
    .fetch(conn)
}

fn favorites(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', user_id, 'kind', kind, 'id', ref_id,
              'ref', CASE kind
                WHEN 'track' THEN (SELECT path FROM tracks WHERE id = ref_id)
                WHEN 'album' THEN (SELECT f.path FROM albums AS a JOIN folders AS f ON f.id = a.folder_id
                                   WHERE a.id = ref_id)
                ELSE (SELECT name FROM artists WHERE id = ref_id)
              END,
              'created_at', created_at) AS "row!: String"
           FROM favorites"#
    )
    .fetch(conn)
}

fn disabled_tracks(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', d.user_id, 'track_id', d.track_id, 'path', t.path,
              'created_at', d.created_at) AS "row!: String"
           FROM disabled_tracks AS d JOIN tracks AS t ON t.id = d.track_id"#
    )
    .fetch(conn)
}

fn plays(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'id', p.id, 'user_id', p.user_id, 'track_id', p.track_id, 'path', t.path,
              'played_at', p.played_at, 'listened_ms', p.listened_ms, 'source', p.source,
              'client', p.client) AS "row!: String"
           FROM plays AS p JOIN tracks AS t ON t.id = p.track_id
           ORDER BY p.id"#
    )
    .fetch(conn)
}

fn playlist_plays(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', user_id, 'playlist_id', playlist_id, 'played_at', played_at
           ) AS "row!: String"
           FROM playlist_plays ORDER BY user_id, playlist_id"#
    )
    .fetch(conn)
}

fn play_stats(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', s.user_id, 'track_id', s.track_id, 'path', t.path,
              'play_count', s.play_count, 'last_played_at', s.last_played_at) AS "row!: String"
           FROM play_stats AS s JOIN tracks AS t ON t.id = s.track_id"#
    )
    .fetch(conn)
}

/// The play queue of each user: `tracks` in order, each `track_id` and `path` (null for a track
/// gone from the library).
fn queue(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', q.user_id,
              'tracks', json((SELECT json_group_array(json_object('track_id', e.id, 'path', e.path))
                         FROM (SELECT j.value AS id, t.path FROM json_each(q.track_ids) AS j
                               LEFT JOIN tracks AS t ON t.id = j.value ORDER BY j.key) AS e)),
              'current_index', q.current_index, 'position_ms', q.position_ms,
              'updated_at', q.updated_at, 'changed_by', q.changed_by) AS "row!: String"
           FROM play_queue AS q ORDER BY q.user_id"#
    )
    .fetch(conn)
}
