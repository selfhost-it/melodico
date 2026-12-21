//! The prompt of a generated playlist cover: a draft from the name, the description and the
//! main genres of the playlist, which the user may change, and the fixed instructions on format and
//! style that every prompt ends with, whatever the user wrote. See docs/playlists.md, "Covers".

use super::cover::track_ids;
use super::{Error, cover_owned};
use crate::db::Db;

/// The instructions every cover prompt ends with: the user cannot take them away.
pub const COVER_RULES: &str = "Format and style, always: a square image of 1024×1024 pixels, the \
    cover of a music playlist. No text, letters, numbers, words or logos anywhere in the image. No \
    real people: no faces or likenesses of real, recognizable persons.";

/// The most characters of the part of the prompt the user writes.
pub const PROMPT_MAX: usize = 2000;

/// The most main genres a draft names.
const GENRES: i64 = 3;

/// What a draft says of a playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverFacts {
    pub name: String,
    pub description: String,
    /// The most frequent main genres of its available tracks, the most frequent first.
    pub genres: Vec<String>,
}

/// Use the playlist owner's library for smart rules, even for an admin.
pub async fn cover_facts(db: &Db, user: i64, admin: bool, id: i64) -> Result<CoverFacts, Error> {
    let playlist = {
        let mut conn = db.read().acquire().await?;
        cover_owned(&mut conn, user, admin, id).await?
    };
    let row = sqlx::query!("SELECT name, description FROM playlists WHERE id = ?", id)
        .fetch_optional(db.read())
        .await?
        .ok_or(Error::NotFound)?;
    let ids = track_ids(db, id, playlist.owner, playlist.smart).await?;
    let genres = sqlx::query_scalar!(
        r#"SELECT g.name AS "name!" FROM json_each(?1) AS j
           JOIN tracks AS t ON t.id = j.value AND t.missing_since IS NULL
           JOIN track_genres AS tg ON tg.track_id = t.id AND tg.position = 0
           JOIN genres AS g ON g.id = tg.genre_id
           GROUP BY g.id ORDER BY count(*) DESC, min(j.key) LIMIT ?2"#,
        ids,
        GENRES
    )
    .fetch_all(db.read())
    .await?;
    Ok(CoverFacts {
        name: row.name,
        description: row.description,
        genres,
    })
}

#[derive(Clone, Copy)]
pub enum Language {
    English,
    Italian,
}

/// The draft of the prompt: the part the user sees and may change. The mood comes from the genres,
/// the name and the description: the library has no mood of its own.
pub fn draft(facts: &CoverFacts, language: Language) -> String {
    let name = facts.name.trim();
    let (title, about, genres, mood) = match language {
        Language::English => (
            format!(r#"Cover art for the music playlist "{name}"."#),
            "About the playlist",
            "Main genres",
            "Mood: the atmosphere of this music, told with colors, shapes, light and texture.",
        ),
        Language::Italian => (
            format!("Copertina per la playlist musicale «{name}»."),
            "Descrizione della playlist",
            "Generi principali",
            "Atmosfera: racconta lo spirito di questa musica con colori, forme, luce e materiali.",
        ),
    };
    let mut lines = vec![title];
    let description = facts.description.trim();
    if !description.is_empty() {
        lines.push(format!("{about}: {description}"));
    }
    if !facts.genres.is_empty() {
        lines.push(format!("{genres}: {}.", facts.genres.join(", ")));
    }
    lines.push(mood.to_owned());
    let draft = lines.join("\n");
    draft.chars().take(PROMPT_MAX).collect()
}

/// The prompt sent to the image generator: `prompt`, as the user left it, then [`COVER_RULES`].
/// `Invalid` if `prompt` is empty or longer than [`PROMPT_MAX`] characters.
pub fn full_prompt(prompt: &str) -> Result<String, Error> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err(Error::Invalid("the prompt is empty"));
    }
    if prompt.chars().count() > PROMPT_MAX {
        return Err(Error::Invalid("the prompt has more than 2000 characters"));
    }
    Ok(format!("{prompt}\n\n{COVER_RULES}"))
}

#[cfg(test)]
mod tests;
