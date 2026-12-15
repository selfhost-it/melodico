//! The sections of the radio: personal stations, favorites and history. Stations are named
//! by id: the radio-browser uuid, the same on every server, or the id of a personal station.

use sqlx::SqliteConnection;

use super::{Rows, Section};

pub const RADIO_STATIONS: Section = Section {
    name: "radio_stations",
    tables: &["radio_custom_stations"],
    rows: radio_stations,
};

pub const RADIO_FAVORITES: Section = Section {
    name: "radio_favorites",
    tables: &["radio_favorites"],
    rows: radio_favorites,
};

pub const RADIO_HISTORY: Section = Section {
    name: "radio_history",
    tables: &["radio_history"],
    rows: radio_history,
};

/// The personal stations.
fn radio_stations(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'id', id, 'owner_id', owner_id, 'name', name, 'url', url, 'homepage', homepage,
              'logo', logo, 'published', published, 'created_at', created_at) AS "row!: String"
           FROM radio_custom_stations ORDER BY owner_id, created_at, id"#
    )
    .fetch(conn)
}

fn radio_favorites(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', user_id, 'station', station, 'position', position,
              'created_at', created_at) AS "row!: String"
           FROM radio_favorites ORDER BY user_id, position"#
    )
    .fetch(conn)
}

fn radio_history(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"SELECT json_object(
              'user_id', user_id, 'station', station, 'started_at', started_at) AS "row!: String"
           FROM radio_history ORDER BY id"#
    )
    .fetch(conn)
}
