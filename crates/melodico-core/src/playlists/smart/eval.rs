//! Evaluating a smart playlist: its tracks now, with the data of its owner.

use std::collections::HashMap;

use jiff::ZonedDateTime;
use jiff::civil::Date;
use sha2::{Digest, Sha256};
use sqlx::{QueryBuilder, Row};

use super::sql::{push_cond, push_match, push_order, push_pool};
use super::{Checked, Match};
use crate::db::Db;
use crate::library::tracks::{self, Track};
use crate::playlists::Error;

/// Whose data, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// The owner of the playlist: their ratings, plays, favorites and disabled tracks count.
    pub owner: i64,
    /// Unix seconds: "negli ultimi 7 giorni" counts back from here.
    pub now: i64,
    /// Shuffles the order "a caso": see [`seed`].
    pub seed: i64,
    /// Counts the tracks of each rule too, as the preview does: a pass over the whole library.
    pub hits: bool,
}

impl Context {
    /// The playlist `id` of `owner` now, in the local time of the server.
    pub fn today(owner: i64, id: i64) -> Context {
        let now = ZonedDateTime::now();
        Context {
            owner,
            now: now.timestamp().as_second(),
            seed: seed(id, now.date()),
            hits: false,
        }
    }
}

/// The time until the next local midnight, when the order "a caso" and the periods change; an hour
/// if the time zone cannot tell.
pub fn until_midnight() -> std::time::Duration {
    let now = ZonedDateTime::now();
    let midnight = now.tomorrow().and_then(|day| day.start_of_day());
    midnight
        .ok()
        .and_then(|midnight| now.duration_until(&midnight).try_into().ok())
        .unwrap_or(std::time::Duration::from_secs(3600))
}

/// The seed of the order "a caso" of the playlist `id` on `date`: the order stays the same all day
/// and changes the next.
pub fn seed(id: i64, date: Date) -> i64 {
    let digest = Sha256::digest(format!("{id}/{date}"));
    let first = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    i64::from(first & 0x7fff_ffff)
}

/// What a smart playlist holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Its tracks, within its limit.
    pub total: i64,
    /// The length of those tracks.
    pub duration_ms: i64,
    /// The tracks that meet the rules, before the limit.
    pub matched: i64,
    /// For each rule, the tracks that meet it.
    pub hits: Vec<i64>,
    /// The tracks from `offset`, at most `count`, in order.
    pub ids: Vec<i64>,
}

/// Evaluates `smart` in `ctx`: its tracks from `offset`, at most `count`, and the counts. Two
/// queries at the same time, each on a connection of its own: the counts, and the ids in order.
pub async fn evaluate(
    db: &Db,
    ctx: Context,
    smart: &Checked,
    offset: i64,
    count: i64,
) -> Result<Outcome, Error> {
    let (counts, rows) = tokio::try_join!(
        counts(db, ctx, smart),
        ordered(db, ctx, smart, offset, count)
    )?;
    let (matched, all_ms, hits) = counts;
    if smart.limit.is_none() {
        let ids = rows.into_iter().map(|(id, _)| id).collect();
        return Ok(Outcome {
            total: matched,
            duration_ms: all_ms,
            matched,
            hits,
            ids,
        });
    }
    // With a limit the rows are every track of the playlist: at most 1000.
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let duration_ms = rows.iter().map(|(_, ms)| ms).sum();
    let skip = usize::try_from(offset).unwrap_or(usize::MAX);
    let take = usize::try_from(count).unwrap_or(0);
    let ids = rows
        .into_iter()
        .skip(skip)
        .take(take)
        .map(|(id, _)| id)
        .collect();
    Ok(Outcome {
        total,
        duration_ms,
        matched,
        hits,
        ids,
    })
}

/// The tracks that meet the rules, their length, and, with `ctx.hits`, the tracks that meet each
/// rule.
async fn counts(db: &Db, ctx: Context, smart: &Checked) -> Result<(i64, i64, Vec<i64>), Error> {
    if !ctx.hits {
        // Only the rules: SQLite may start from an index, as the tracks of a genre.
        let mut q = QueryBuilder::new("SELECT count(*), coalesce(sum(t.duration_ms), 0), 0");
        push_pool(&mut q, ctx.owner);
        push_match(&mut q, smart.matching, &smart.conds, ctx.now);
        let row = q.build().fetch_one(db.read()).await?;
        return Ok((row.try_get(0)?, row.try_get(1)?, Vec::new()));
    }
    let n = smart.conds.len();
    // m: the track meets the rules; h0, h1…: it meets each rule.
    let joint = match smart.matching {
        Match::All => " AND ",
        Match::Any => " OR ",
    };
    let m = match n {
        0 => "1".to_owned(),
        _ => (0..n)
            .map(|i| format!("h{i}"))
            .collect::<Vec<_>>()
            .join(joint),
    };
    let mut q = QueryBuilder::new("SELECT coalesce(sum(");
    q.push(&m)
        .push("), 0), coalesce(sum(CASE WHEN ")
        .push(&m)
        .push(" THEN dur END), 0)");
    for i in 0..n {
        q.push(", coalesce(sum(h").push(i).push("), 0)");
    }
    q.push(" FROM (SELECT t.duration_ms AS dur");
    for (i, cond) in smart.conds.iter().enumerate() {
        q.push(", coalesce((");
        push_cond(&mut q, cond, ctx.now);
        q.push("), 0) AS h").push(i);
    }
    q.push(", 0");
    push_pool(&mut q, ctx.owner);
    // A subquery with a LIMIT is not merged into an aggregate: each rule runs once per track.
    q.push(" LIMIT -1)");
    let row = q.build().fetch_one(db.read()).await?;
    let hits = (0..n)
        .map(|i| row.try_get::<i64, _>(i + 2))
        .collect::<Result<Vec<i64>, _>>()?;
    Ok((row.try_get(0)?, row.try_get(1)?, hits))
}

/// The ids and lengths of the tracks that meet the rules, in order: with a limit, all of them;
/// else those from `offset`, at most `count`.
async fn ordered(
    db: &Db,
    ctx: Context,
    smart: &Checked,
    offset: i64,
    count: i64,
) -> Result<Vec<(i64, i64)>, Error> {
    let (offset, count) = match smart.limit {
        Some(limit) => (0, i64::from(limit)),
        None => (offset.max(0), count.max(0)),
    };
    let mut q = QueryBuilder::new("SELECT t.id, t.duration_ms");
    push_pool(&mut q, ctx.owner);
    push_match(&mut q, smart.matching, &smart.conds, ctx.now);
    push_order(&mut q, smart.order, ctx.seed);
    q.push(" LIMIT ")
        .push_bind(count)
        .push(" OFFSET ")
        .push_bind(offset);
    let rows = q.build().fetch_all(db.read()).await?;
    rows.iter()
        .map(|row| -> Result<(i64, i64), Error> { Ok((row.try_get(0)?, row.try_get(1)?)) })
        .collect()
}

/// As [`evaluate`], with at most `count` tracks drawn at random from the whole playlist, within its
/// limit, without the ones `reader` disabled; they come in the order of the playlist.
pub(super) async fn draw(
    db: &Db,
    ctx: Context,
    smart: &Checked,
    reader: i64,
    count: i64,
) -> Result<Outcome, Error> {
    let mut q = QueryBuilder::new("SELECT t.id, 0");
    push_pool(&mut q, ctx.owner);
    q.push(" AND t.id IN (SELECT id FROM (SELECT t.id, 0");
    push_pool(&mut q, ctx.owner);
    push_match(&mut q, smart.matching, &smart.conds, ctx.now);
    if let Some(limit) = smart.limit {
        push_order(&mut q, smart.order, ctx.seed);
        q.push(" LIMIT ").push_bind(i64::from(limit));
    }
    q.push(") WHERE id NOT IN (SELECT track_id FROM disabled_tracks WHERE user_id = ")
        .push_bind(reader)
        .push(") ORDER BY random() LIMIT ")
        .push_bind(count)
        .push(")");
    push_order(&mut q, smart.order, ctx.seed);
    let (counts, ids) = tokio::try_join!(evaluate(db, ctx, smart, 0, 0), async {
        Ok(q.build_query_scalar().fetch_all(db.read()).await?)
    })?;
    Ok(Outcome { ids, ..counts })
}

/// The tracks `ids` as `reader` sees them, in that order; a track gone meanwhile is left out.
pub async fn tracks(db: &Db, reader: i64, ids: &[i64]) -> Result<Vec<Track>, Error> {
    let mut q = QueryBuilder::new("");
    tracks::select(&mut q, reader, "0");
    q.push(" AND t.id IN (SELECT value FROM json_each(")
        .push_bind(serde_json::to_string(ids).expect("ids serialize"))
        .push("))");
    let mut found: HashMap<i64, Track> = tracks::fetch(db, q)
        .await?
        .into_iter()
        .map(|t| (t.id, t))
        .collect();
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

#[cfg(test)]
mod tests;
