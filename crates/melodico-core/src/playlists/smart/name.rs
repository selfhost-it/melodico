//! The name the rules suggest, as the rules editor does: "Nome proposto dalle regole.
//! Puoi cambiarlo.", and the names of the genres and artists in them.

use serde::Serialize;

use super::{Checked, Cmp, Cond};
use crate::db::Db;
use crate::library::Named;
use crate::playlists::Error;

/// A name in Italian and English.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = SmartName)]
pub struct Names {
    pub it: String,
    pub en: String,
}

/// The name for the first rules "Genere è" and "Voto almeno" of `smart`, if any.
pub(crate) async fn propose(db: &Db, smart: &Checked) -> Result<Names, Error> {
    let genre = smart.conds.iter().find_map(|c| match c {
        Cond::Genre(true, id) => Some(*id),
        _ => None,
    });
    let stars = smart.conds.iter().find_map(|c| match c {
        Cond::Rating(Cmp::Gte, n) => Some(*n),
        _ => None,
    });
    let genre = match genre {
        Some(id) => {
            sqlx::query_scalar!("SELECT name FROM genres WHERE id = ?", id)
                .fetch_optional(db.read())
                .await?
        }
        None => None,
    };
    Ok(phrase(genre.as_deref(), stars))
}

/// The genres and the artists that the rules of `smart` name, also those without tracks now.
pub(crate) async fn named(db: &Db, smart: &Checked) -> Result<(Vec<Named>, Vec<Named>), Error> {
    let ids = |of: fn(&Cond) -> Option<i64>| {
        let ids: Vec<i64> = smart.conds.iter().filter_map(of).collect();
        serde_json::to_string(&ids).expect("ids serialize")
    };
    let genres = ids(|cond| match cond {
        Cond::Genre(_, id) => Some(*id),
        _ => None,
    });
    let artists = ids(|cond| match cond {
        Cond::Artist(_, id) => Some(*id),
        _ => None,
    });
    let genres = sqlx::query_as!(
        Named,
        r#"SELECT id AS "id!", name FROM genres WHERE id IN (SELECT value FROM json_each(?))"#,
        genres
    )
    .fetch_all(db.read())
    .await?;
    let artists = sqlx::query_as!(
        Named,
        r#"SELECT id AS "id!", name FROM artists WHERE id IN (SELECT value FROM json_each(?))"#,
        artists
    )
    .fetch_all(db.read())
    .await?;
    Ok((genres, artists))
}

/// "Elettronica da 4 stelle", "Elettronica · smart", "Voto 4 e più" or "Nuova playlist smart".
pub(crate) fn phrase(genre: Option<&str>, stars: Option<i64>) -> Names {
    let (it, en) = match (genre, stars) {
        (Some(g), Some(1)) => (format!("{g} da 1 stella"), format!("{g}, 1 star and up")),
        (Some(g), Some(n)) => (
            format!("{g} da {n} stelle"),
            format!("{g}, {n} stars and up"),
        ),
        (Some(g), None) => (format!("{g} · smart"), format!("{g} · smart")),
        (None, Some(n)) => (format!("Voto {n} e più"), format!("Rated {n} and up")),
        (None, None) => ("Nuova playlist smart".into(), "New smart playlist".into()),
    };
    Names { it, en }
}
