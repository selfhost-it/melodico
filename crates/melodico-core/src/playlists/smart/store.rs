//! Smart playlists in the database: creating one, its page now, its preview while the rules are
//! edited, and the tracks of its collage.

use serde::Serialize;

use super::eval::draw;
use super::name::{Names, named, propose};
use super::{Checked, Cond, Context, Definition, evaluate, tracks};
use crate::db::Db;
use crate::library::tracks::Track;
use crate::playlists::read::{Entry, Playlist, Summary};
use crate::playlists::{Error, write};
use crate::search;

/// The tracks a preview shows when the request names no count.
pub const PREVIEW: i64 = 50;
/// The tracks of a smart playlist whose albums make its collage.
const COLLAGE: i64 = 500;

/// What the rules give now, while they are edited ("Anteprima").
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = SmartPreview)]
pub struct Preview {
    /// The tracks of the playlist, within its limit.
    pub total: i64,
    /// The tracks that meet the rules, before the limit.
    pub matched: i64,
    /// The length of the tracks of the playlist.
    pub duration_ms: i64,
    /// For each rule, the tracks that meet it.
    pub hits: Vec<i64>,
    /// The tracks asked for, in order: by default the first 50.
    pub tracks: Vec<Track>,
    /// The name the rules suggest.
    pub name: Names,
}

/// `def` checked: `Error::Rules` with its problems.
fn checked(def: &Definition) -> Result<Checked, Error> {
    def.check().map_err(Error::Rules)
}

/// Store the checked ids in selection order, using a scalar for a single choice.
pub(crate) fn columns(def: &Definition) -> Result<(String, String, Option<i64>), Error> {
    let smart = checked(def)?;
    let mut def = def.clone();
    for (rule, cond) in def.rules.iter_mut().zip(smart.conds) {
        if let Cond::Genre(_, ids) | Cond::Artist(_, ids) = cond {
            rule.value = match ids.as_slice() {
                [id] => (*id).into(),
                _ => ids.into(),
            };
        }
    }
    let rules = serde_json::to_string(&def).expect("a definition serializes");
    let sort = serde_json::to_value(def.order).expect("an order serializes");
    let sort = sort.as_str().unwrap_or_default().to_owned();
    Ok((rules, sort, def.limit.map(i64::from)))
}

/// A new smart playlist of `user` with the rules `def`, not shared: its id.
pub async fn create(
    db: &Db,
    user: i64,
    title: &str,
    about: &str,
    def: &Definition,
) -> Result<i64, Error> {
    let (title, about) = (write::name(title)?, write::description(about)?);
    let (rules, sort, limit) = columns(def)?;
    let mut tx = db.begin_write().await?;
    let id = sqlx::query!(
        "INSERT INTO playlists (owner_id, name, description, kind, rules, sort, limit_n)
         VALUES (?, ?, ?, 'smart', ?, ?, ?)",
        user,
        title,
        about,
        rules,
        sort,
        limit
    )
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    search::sync(&mut tx).await?;
    tx.commit().await?;
    Ok(id)
}

/// The rules of the smart playlist `id`, as saved and checked.
async fn stored(db: &Db, id: i64) -> Result<(Definition, Checked), Error> {
    decoded(db, id)
        .await?
        .ok_or_else(|| Error::Internal(format!("unreadable rules for smart playlist {id}")))
}

/// Unreadable definitions are distinct from a missing playlist or a database error.
async fn decoded(db: &Db, id: i64) -> Result<Option<(Definition, Checked)>, Error> {
    let rules = sqlx::query_scalar!(
        "SELECT rules FROM playlists WHERE id = ? AND kind = 'smart'",
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    Ok(rules.and_then(|rules| {
        let def: Definition = serde_json::from_str(&rules).ok()?;
        let smart = def.check().ok()?;
        Some((def, smart))
    }))
}

/// The page of a smart playlist, from its `summary` as `reader` sees it: its tracks now, with the
/// data of its owner, from `offset`, at most `count`; without `offset`, as many drawn from all of them.
pub(crate) async fn page(
    db: &Db,
    reader: i64,
    mut summary: Summary,
    offset: Option<i64>,
    count: i64,
) -> Result<Playlist, Error> {
    let (def, smart) = stored(db, summary.id).await?;
    let ctx = Context::today(summary.owner_id, summary.id);
    let outcome = match offset {
        Some(offset) => evaluate(db, ctx, &smart, offset, count).await?,
        None => draw(db, ctx, &smart, reader, count).await?,
    };
    summary.track_count = outcome.total;
    summary.duration_ms = outcome.duration_ms;
    let (rule_genres, rule_artists) = named(db, &smart).await?;
    let tracks = tracks(db, reader, &outcome.ids)
        .await?
        .into_iter()
        .zip(offset.unwrap_or(0).max(0)..)
        .map(|(track, position)| Entry {
            entry_id: None,
            unavailable: None,
            position,
            track_id: track.id,
            added_at: track.added_at,
            track: Some(track),
        })
        .collect();
    Ok(Playlist {
        summary,
        smart: Some(def),
        rule_genres,
        rule_artists,
        tracks,
    })
}

/// `summary` of a smart playlist with its tracks and their length now, as its page has them.
pub(crate) async fn count(db: &Db, summary: &mut Summary) -> Result<(), Error> {
    let Some((_, smart)) = decoded(db, summary.id).await? else {
        summary.track_count = 0;
        summary.duration_ms = 0;
        return Ok(());
    };
    let ctx = Context::today(summary.owner_id, summary.id);
    let outcome = evaluate(db, ctx, &smart, 0, 0).await?;
    summary.track_count = outcome.total;
    summary.duration_ms = outcome.duration_ms;
    Ok(())
}

/// The first tracks of the smart playlist `id` of `owner` now, for its collage.
pub(crate) async fn collage_tracks(db: &Db, id: i64, owner: i64) -> Result<Vec<i64>, Error> {
    ordered_ids(db, id, owner, COLLAGE).await
}

/// Evaluate the owner's rules without building the web track models.
pub(crate) async fn ordered_ids(
    db: &Db,
    id: i64,
    owner: i64,
    count: i64,
) -> Result<Vec<i64>, Error> {
    let (_, smart) = stored(db, id).await?;
    let ctx = Context::today(owner, id);
    Ok(evaluate(db, ctx, &smart, 0, count).await?.ids)
}

/// What the rules `def` of `user` give now, with their tracks from `offset`, at most `count`:
/// `Error::Rules` if they are not valid. The order "a caso" is that of the smart playlist `id`
/// today, as its page has it; 0 for a new one.
pub async fn preview(
    db: &Db,
    user: i64,
    def: &Definition,
    id: i64,
    offset: i64,
    count: i64,
) -> Result<Preview, Error> {
    let smart = checked(def)?;
    let ctx = Context {
        hits: true,
        ..Context::today(user, id)
    };
    let (outcome, name) = tokio::try_join!(
        evaluate(db, ctx, &smart, offset, count),
        propose(db, &smart)
    )?;
    Ok(Preview {
        total: outcome.total,
        matched: outcome.matched,
        duration_ms: outcome.duration_ms,
        hits: outcome.hits,
        tracks: tracks(db, user, &outcome.ids).await?,
        name,
    })
}

#[cfg(test)]
mod tests;
