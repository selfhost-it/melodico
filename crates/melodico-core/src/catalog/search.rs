//! The search of the apps: `search2` and `search3` page through the artists, albums and
//! songs that hold a query. The empty query gives every item, so the apps can copy the library page
//! by page: by id, which never changes, so no page repeats or skips an item.

use sqlx::{QueryBuilder, Sqlite};

use super::present_artist;
use crate::db::Db;
use crate::library::Error;
use crate::search::{Kind, push_hits};

/// The ids of the items of `kind` (an artist, an album or a track) whose name holds `query`,
/// `count` of them after `offset`: the best match first (whole name, start, elsewhere), then by
/// name and id. Every item by id for an empty query. Only the items the library shows.
pub async fn search(
    db: &Db,
    kind: Kind,
    query: &str,
    count: i64,
    offset: i64,
) -> Result<Vec<i64>, Error> {
    let (table, alias, shown, order) = match kind {
        Kind::Artist => ("artists AS ar", "ar", present_artist!(), "ar.sort_name"),
        Kind::Album => ("albums AS al", "al", "al.track_count > 0", "al.sort_title"),
        Kind::Track => (
            "tracks AS t",
            "t",
            "t.missing_since IS NULL",
            "t.sort_title",
        ),
        // Playlists are not in the library of the apps.
        Kind::Playlist => return Ok(Vec::new()),
    };
    let mut q = QueryBuilder::<Sqlite>::new("SELECT ");
    q.push(alias).push(".id FROM (");
    if push_hits(&mut q, kind, query) {
        q.push(") AS h CROSS JOIN ")
            .push(table)
            .push(" ON ")
            .push(alias)
            .push(".id = h.id");
        q.push(" WHERE ").push(shown);
        q.push(" ORDER BY h.how, ")
            .push(order)
            .push(", ")
            .push(alias)
            .push(".id");
    } else {
        q = QueryBuilder::new("SELECT ");
        q.push(alias).push(".id FROM ").push(table);
        q.push(" WHERE ")
            .push(shown)
            .push(" ORDER BY ")
            .push(alias)
            .push(".id");
    }
    q.push(" LIMIT ")
        .push_bind(count)
        .push(" OFFSET ")
        .push_bind(offset);
    Ok(q.build_query_scalar().fetch_all(db.read()).await?)
}
