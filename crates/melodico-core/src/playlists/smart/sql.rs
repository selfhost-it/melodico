//! The SQL of the rules. Every piece of SQL text is a fragment of this code, chosen by the checked
//! rule ([`Cond`]); every value of a rule is bound (`push_bind`). No text of a request becomes SQL.

use sqlx::{QueryBuilder, Sqlite};

use super::{Cmp, Cond, Match, Order, Quality};
use crate::library::tracks;

/// Seconds in a day.
const DAY: i64 = 86_400;
/// A prime below 2^31: the random key stays far within 64 bits.
const PRIME: &str = "2147483647";

/// Adds, after the columns, the tracks of the library that `owner` has not disabled, with the data
/// of the owner: `t` the track, `al` its album, `r`, `f`, `s` the rating, favorite and plays.
/// The last column must be an expression: the query names it `sort_key`. The query ends with a
/// `WHERE`: add conditions with `AND`.
pub(super) fn push_pool(q: &mut QueryBuilder<Sqlite>, owner: i64) {
    tracks::from(q, owner);
    q.push(" AND d.track_id IS NULL");
}

/// Adds `cond` on a track of [`push_pool`], as of `now` (Unix seconds).
pub(super) fn push_cond(q: &mut QueryBuilder<Sqlite>, cond: &Cond, now: i64) {
    let since = |days: i64| now - days * DAY;
    match *cond {
        Cond::Rating(cmp, n) => compare(q, "coalesce(r.rating, 0)", cmp, n),
        Cond::Year(cmp, n) => compare(q, "coalesce(t.year, al.year)", cmp, n),
        Cond::Plays(cmp, n) => compare(q, "coalesce(s.play_count, 0)", cmp, n),
        Cond::Duration(cmp, minutes) => compare(q, "t.duration_ms", cmp, minutes * 60_000),
        Cond::Genre(is, ref ids) | Cond::Artist(is, ref ids) => {
            // Membership counts each track once even if several credits match.
            q.push(if is { "t.id IN" } else { "t.id NOT IN" }).push(
                if matches!(cond, Cond::Genre(..)) {
                    " (SELECT track_id FROM track_genres WHERE genre_id"
                } else {
                    " (SELECT track_id FROM track_artists WHERE artist_id"
                },
            );
            if let [id] = ids.as_slice() {
                q.push(" = ").push_bind(*id);
            } else {
                q.push(" IN (SELECT value FROM json_each(")
                    .push_bind(serde_json::to_string(ids).expect("ids serialize"))
                    .push("))");
            }
            q.push(")");
        }
        Cond::LastPlayed(true, days) => {
            q.push("s.last_played_at >= ").push_bind(since(days));
        }
        Cond::LastPlayed(false, days) => {
            q.push("(s.last_played_at IS NULL OR s.last_played_at < ")
                .push_bind(since(days))
                .push(")");
        }
        Cond::Added(within, days) => {
            q.push(if within {
                "t.added_at >= "
            } else {
                "t.added_at < "
            })
            .push_bind(since(days));
        }
        Cond::Favorite(yes) => {
            q.push(if yes {
                "f.ref_id IS NOT NULL"
            } else {
                "f.ref_id IS NULL"
            });
        }
        Cond::Quality(is, class) => {
            q.push(if is { "(" } else { "NOT (" })
                .push(match class {
                    Quality::Hires => "t.is_lossless = 1 AND t.is_hires = 1",
                    Quality::Lossless => "t.is_lossless = 1 AND t.is_hires = 0",
                    Quality::Lossy => "t.is_lossless = 0",
                })
                .push(")");
        }
    }
}

fn compare(q: &mut QueryBuilder<Sqlite>, expr: &'static str, cmp: Cmp, value: i64) {
    let op = match cmp {
        Cmp::Gte => " >= ",
        Cmp::Lte => " <= ",
        Cmp::Eq => " = ",
        Cmp::Gt => " > ",
        Cmp::Lt => " < ",
    };
    q.push(expr).push(op).push_bind(value);
}

/// Adds `AND` the rules `conds`, all or any of them; nothing without rules.
pub(super) fn push_match(q: &mut QueryBuilder<Sqlite>, matching: Match, conds: &[Cond], now: i64) {
    if conds.is_empty() {
        return;
    }
    let joint = match matching {
        Match::All => " AND ",
        Match::Any => " OR ",
    };
    q.push(" AND (");
    for (i, cond) in conds.iter().enumerate() {
        if i > 0 {
            q.push(joint);
        }
        q.push("(");
        push_cond(q, cond, now);
        q.push(")");
    }
    q.push(")");
}

/// Adds the `ORDER BY` of `order`, ties by track id. `seed` shuffles the random order.
pub(super) fn push_order(q: &mut QueryBuilder<Sqlite>, order: Order, seed: i64) {
    q.push(" ORDER BY ");
    match order {
        Order::Rating => q.push("coalesce(r.rating, 0) DESC, coalesce(s.play_count, 0) DESC"),
        Order::Plays => q.push("coalesce(s.play_count, 0) DESC"),
        Order::Longest => q.push("t.duration_ms DESC"),
        Order::Shortest => q.push("t.duration_ms ASC"),
        Order::Added => q.push("t.added_at DESC"),
        Order::LastPlayed => q.push("coalesce(s.last_played_at, 0) DESC"),
        Order::Year => q.push("coalesce(t.year, al.year, 0) DESC"),
        Order::Title => q.push("t.sort_title ASC"),
        Order::ArtistAlbum => q.push(tracks::ARTIST).push(" ASC"),
        Order::Random => {
            // x = (id * a + seed) mod p, then x² mod p: a different shuffle for each seed.
            let x = |q: &mut QueryBuilder<Sqlite>| {
                q.push("((t.id * 1103515245 + ")
                    .push_bind(seed)
                    .push(") % ")
                    .push(PRIME)
                    .push(")");
            };
            x(q);
            q.push(" * ");
            x(q);
            q.push(" % ").push(PRIME).push(" ASC")
        }
    };
    q.push(", t.id ASC");
}
