//! The name the rules suggest, as the rules editor does: "Nome proposto dalle regole.
//! Puoi cambiarlo."

use serde::Serialize;

use super::{Checked, Cmp, Cond};
use crate::db::Db;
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
