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

/// Artists for the rule editor, including guests and tracks on compilations.
pub async fn artists(db: &Db) -> Result<Vec<Named>, Error> {
    Ok(sqlx::query_as!(
        Named,
        r#"SELECT id AS "id!", name FROM artists
           WHERE album_count > 0 OR track_count > 0 OR featured_count > 0
           ORDER BY sort_name, id"#
    )
    .fetch_all(db.read())
    .await?)
}

/// Use the first positive genre rule, otherwise the first positive artist rule.
pub(crate) async fn propose(db: &Db, smart: &Checked) -> Result<Names, Error> {
    let genres = smart.conds.iter().find_map(|c| match c {
        Cond::Genre(true, ids) => Some(ids),
        _ => None,
    });
    let artists = smart.conds.iter().find_map(|c| match c {
        Cond::Artist(true, ids) => Some(ids),
        _ => None,
    });
    let stars = smart.conds.iter().find_map(|c| match c {
        Cond::Rating(Cmp::Gte, n) => Some(*n),
        _ => None,
    });
    let (ids, names) = if let Some(ids) = genres {
        (ids, genre_names(db, ids).await?)
    } else if let Some(ids) = artists {
        (ids, artist_names(db, ids).await?)
    } else {
        return Ok(phrase(None, stars));
    };
    let label = |id: i64| {
        names
            .iter()
            .find(|item| item.id == id)
            .map_or_else(|| format!("#{id}"), |item| item.name.clone())
    };
    let first = label(ids[0]);
    let (it, en) = match ids.as_slice() {
        [_] => return Ok(phrase(Some(&first), stars)),
        [_, second] => {
            let second = label(*second);
            (
                format!("{first} o {second}"),
                format!("{first} or {second}"),
            )
        }
        _ => {
            let rest = ids.len() - 1;
            (
                format!("{first} e altri {rest}"),
                format!("{first} and {rest} more"),
            )
        }
    };
    Ok(Names {
        it: phrase(Some(&it), stars).it,
        en: phrase(Some(&en), stars).en,
    })
}

/// The genres and the artists that the rules name, including those without tracks now.
pub(crate) async fn named(db: &Db, smart: &Checked) -> Result<(Vec<Named>, Vec<Named>), Error> {
    let (mut genres, mut artists) = (Vec::new(), Vec::new());
    for cond in &smart.conds {
        match cond {
            Cond::Genre(_, ids) => genres.extend_from_slice(ids),
            Cond::Artist(_, ids) => artists.extend_from_slice(ids),
            _ => {}
        }
    }
    Ok((
        genre_names(db, &genres).await?,
        artist_names(db, &artists).await?,
    ))
}

async fn genre_names(db: &Db, ids: &[i64]) -> Result<Vec<Named>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let genres = serde_json::to_string(ids).expect("ids serialize");
    Ok(sqlx::query_as!(
        Named,
        r#"SELECT id AS "id!", name FROM genres WHERE id IN (SELECT value FROM json_each(?))"#,
        genres
    )
    .fetch_all(db.read())
    .await?)
}

async fn artist_names(db: &Db, ids: &[i64]) -> Result<Vec<Named>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let artists = serde_json::to_string(ids).expect("ids serialize");
    Ok(sqlx::query_as!(
        Named,
        r#"SELECT id AS "id!", name FROM artists WHERE id IN (SELECT value FROM json_each(?))"#,
        artists
    )
    .fetch_all(db.read())
    .await?)
}

/// "Elettronica da 4 stelle", "Elettronica · smart", "Voto 4 e più" or "Nuova playlist smart".
pub(crate) fn phrase(subject: Option<&str>, stars: Option<i64>) -> Names {
    let (it, en) = match (subject, stars) {
        (Some(g), Some(1)) => (format!("{g} da 1 stella"), format!("{g}, 1 star and up")),
        (Some(g), Some(n)) => (
            format!("{g} da {n} stelle"),
            format!("{g}, {n} stars and up"),
        ),
        (Some(g), None) => (format!("{g} · smart"), format!("{g} · smart")),
        (None, Some(n)) => (format!("Voto {n} e più"), format!("Rated {n} and up")),
        (None, None) => ("Nuova playlist smart".into(), "New smart playlist".into()),
    };
    let bound = |text: String| {
        text.chars()
            .take(crate::playlists::write::NAME_MAX)
            .collect()
    };
    Names {
        it: bound(it),
        en: bound(en),
    }
}
