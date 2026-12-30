//! Cursor pagination of the lists of the library. A list is sorted by a key, an SQL expression that
//! is never null, then by id in the same direction, so the order is total. Each page but the last
//! ends with a cursor: the sort, the key and the id of its last item, in base64url JSON. The next
//! page starts right after that item, so items added or removed meanwhile shift nothing.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, QueryBuilder, Row, Sqlite};

use super::Error;
use crate::db::Db;

/// The items of a page when the request gives no limit.
pub const DEFAULT_LIMIT: u16 = 100;
/// The most items of a page.
pub const MAX_LIMIT: u16 = 500;

/// A page of a list.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// The cursor of the next page; null on the last page.
    pub next: Option<String>,
    /// The items of the whole list, every page together.
    pub total: i64,
}

/// The direction of a sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Asc,
    Desc,
}

/// The type of the key of a sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyType {
    Int,
    Real,
    Text,
}

/// The key of an item, as a cursor keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Key {
    Int(i64),
    Real(f64),
    Text(String),
}

/// The order of a list: `expr` is SQL from the code, never from the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    /// The name of the sort in the API.
    pub name: &'static str,
    pub expr: &'static str,
    pub key: KeyType,
    pub desc: bool,
}

/// What a cursor holds.
#[derive(Serialize, Deserialize)]
struct Mark {
    sort: String,
    desc: bool,
    key: Key,
    id: i64,
}

/// Where a page starts: after the item with this key and id.
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    key: Key,
    id: i64,
}

/// The items of a page: `limit` within 1 and [`MAX_LIMIT`], [`DEFAULT_LIMIT`] if none.
pub fn limit(limit: Option<u16>) -> u16 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

impl Order {
    /// The order `name`, by `expr` of type `key`: in `direction`, else descending if `desc`.
    pub fn new(
        name: &'static str,
        expr: &'static str,
        key: KeyType,
        desc: bool,
        direction: Option<Direction>,
    ) -> Order {
        let desc = direction.map_or(desc, |d| d == Direction::Desc);
        Order {
            name,
            expr,
            key,
            desc,
        }
    }

    /// Reads `cursor`: an error if it is not a cursor of this order.
    pub fn after(self, cursor: &str) -> Result<After, Error> {
        let invalid = || Error::Invalid("the cursor is not one of this list and sort");
        let json = URL_SAFE_NO_PAD.decode(cursor).map_err(|_| invalid())?;
        let mark: Mark = serde_json::from_slice(&json).map_err(|_| invalid())?;
        let fits = matches!(
            (self.key, &mark.key),
            (KeyType::Int, Key::Int(_))
                | (KeyType::Real, Key::Real(_))
                | (KeyType::Text, Key::Text(_))
        );
        if !fits || mark.sort != self.name || mark.desc != self.desc {
            return Err(invalid());
        }
        Ok(After {
            key: mark.key,
            id: mark.id,
        })
    }

    /// The cursor after `row`, which has the columns `id` and `sort_key`.
    fn cursor(self, row: &SqliteRow) -> Result<String, sqlx::Error> {
        let key = match self.key {
            KeyType::Int => Key::Int(row.try_get("sort_key")?),
            KeyType::Real => Key::Real(row.try_get("sort_key")?),
            KeyType::Text => Key::Text(row.try_get("sort_key")?),
        };
        let mark = Mark {
            sort: self.name.to_owned(),
            desc: self.desc,
            key,
            id: row.try_get("id")?,
        };
        let json = serde_json::to_vec(&mark).expect("a cursor serializes");
        Ok(URL_SAFE_NO_PAD.encode(json))
    }

    /// Adds `AND` the condition of the items after `after`; `id` is the column of the id.
    pub fn push_after(self, q: &mut QueryBuilder<Sqlite>, id: &'static str, after: &After) {
        let op = if self.desc { " < " } else { " > " };
        q.push(" AND (").push(self.expr).push(op);
        push_key(q, &after.key);
        q.push(" OR (").push(self.expr).push(" = ");
        push_key(q, &after.key);
        q.push(" AND ")
            .push(id)
            .push(op)
            .push_bind(after.id)
            .push("))");
    }

    /// Adds the sort, ties by `id`, and the limit of a page of `limit` items: one more, to tell
    /// whether a next page exists.
    pub fn push_sort(self, q: &mut QueryBuilder<Sqlite>, id: &'static str, limit: u16) {
        q.push(" ORDER BY ");
        self.push_terms(q, id, limit);
    }

    /// The sort and limit, also used after a leading grouping column on Albums.
    pub(super) fn push_terms(self, q: &mut QueryBuilder<Sqlite>, id: &'static str, limit: u16) {
        let dir = if self.desc { " DESC" } else { " ASC" };
        q.push(self.expr).push(dir);
        q.push(", ").push(id).push(dir);
        q.push(" LIMIT ").push_bind(i64::from(limit) + 1);
    }

    /// Sorts `q`, ties by `id`, and fetches a page of `limit` items. Each row has the columns of
    /// `T`, `id` and `sort_key` (`self.expr`).
    pub async fn page<T>(
        self,
        db: &Db,
        mut q: QueryBuilder<Sqlite>,
        id: &'static str,
        limit: u16,
        total: i64,
    ) -> Result<Page<T>, Error>
    where
        T: for<'r> FromRow<'r, SqliteRow>,
    {
        self.push_sort(&mut q, id, limit);
        let rows = q.build().fetch_all(db.read()).await?;
        self.collect(&rows, limit, total)
    }

    /// Builds a page from rows read in the caller's transaction, including one lookahead row.
    pub(super) fn collect<T>(
        self,
        rows: &[SqliteRow],
        limit: u16,
        total: i64,
    ) -> Result<Page<T>, Error>
    where
        T: for<'r> FromRow<'r, SqliteRow>,
    {
        let limit = usize::from(limit);
        let next = match rows.get(limit) {
            Some(_) => Some(self.cursor(&rows[limit - 1])?),
            None => None,
        };
        let items = rows.iter().take(limit).map(T::from_row);
        Ok(Page {
            items: items.collect::<Result<_, _>>()?,
            next,
            total,
        })
    }
}

fn push_key(q: &mut QueryBuilder<Sqlite>, key: &Key) {
    match key {
        Key::Int(n) => q.push_bind(*n),
        Key::Real(x) => q.push_bind(*x),
        Key::Text(s) => q.push_bind(s.clone()),
    };
}

/// The rows of a list: `select` adds the query of the list to the builder it is given.
pub async fn total(db: &Db, select: impl FnOnce(&mut QueryBuilder<Sqlite>)) -> Result<i64, Error> {
    let mut q = QueryBuilder::new("SELECT count(*) FROM (");
    select(&mut q);
    q.push(")");
    Ok(q.build_query_scalar::<i64>().fetch_one(db.read()).await?)
}

#[cfg(test)]
mod tests;
