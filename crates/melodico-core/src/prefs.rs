//! Preferences of the interface, per user, so a user finds them on every device. Their
//! types are the schema: a value or a key that is not known is refused. Stored as JSON in
//! `users.prefs`; a key missing there takes its default. The volume stays in the browser. See
//! docs/auth.md, "Profile and preferences".

use serde::{Deserialize, Serialize};

use crate::db::Db;

/// The preferences of a user.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Prefs {
    pub accent: Accent,
    pub cover_size: CoverSize,
    pub album_view: AlbumView,
    /// The view of the Artists page, grid or list as on Albums.
    pub artist_view: AlbumView,
    /// The visible columns of the tracks table.
    pub tracks_columns: Columns,
    pub language: Language,
    pub nav_collapsed: bool,
    /// The background takes the color of the cover.
    pub ambient: bool,
}

impl Default for Prefs {
    /// The defaults of the design.
    fn default() -> Self {
        Prefs {
            accent: Accent::default(),
            cover_size: CoverSize::default(),
            album_view: AlbumView::default(),
            artist_view: AlbumView::default(),
            tracks_columns: Columns::default(),
            language: Language::default(),
            nav_collapsed: false,
            ambient: true,
        }
    }
}

/// The 4 accent colors of the design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub enum Accent {
    #[default]
    #[serde(rename = "#C6F432")]
    Lime,
    #[serde(rename = "#FF6A3D")]
    Orange,
    #[serde(rename = "#8C9BFF")]
    Periwinkle,
    #[serde(rename = "#2FD3C6")]
    Teal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum CoverSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AlbumView {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    It,
    En,
    /// The language of the browser.
    #[default]
    Auto,
}

/// A column of the tracks table that the user can hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Album,
    Rating,
    Plays,
    LastPlayed,
    Genre,
    Year,
    Added,
    Duration,
    Quality,
}

/// The visible columns, each at most once.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(try_from = "Vec<Column>", into = "Vec<Column>")]
pub struct Columns(Vec<Column>);

impl Columns {
    pub fn as_slice(&self) -> &[Column] {
        &self.0
    }
}

impl Default for Columns {
    fn default() -> Self {
        use Column::{Album, Duration, Plays, Quality, Rating};
        Columns(vec![Album, Rating, Plays, Duration, Quality])
    }
}

impl TryFrom<Vec<Column>> for Columns {
    type Error = String;

    fn try_from(columns: Vec<Column>) -> Result<Self, String> {
        for (i, column) in columns.iter().enumerate() {
            if columns[..i].contains(column) {
                return Err(format!("column {column:?} given twice"));
            }
        }
        Ok(Columns(columns))
    }
}

impl From<Columns> for Vec<Column> {
    fn from(columns: Columns) -> Self {
        columns.0
    }
}

/// The preferences of the user `id`, if the user exists.
pub async fn load(db: &Db, id: i64) -> sqlx::Result<Option<Prefs>> {
    let stored = sqlx::query_scalar!("SELECT prefs FROM users WHERE id = ?", id)
        .fetch_optional(db.read())
        .await?;
    Ok(stored.map(|json| parse(&json, id)))
}

/// Stored preferences that the schema no longer accepts give way to the defaults.
fn parse(json: &str, id: i64) -> Prefs {
    // shortcut: one retired value resets them all; migrate the stored JSON when a value is retired.
    serde_json::from_str(json).unwrap_or_else(|e| {
        tracing::warn!(user = id, error = %e, "stored preferences not valid: using the defaults");
        Prefs::default()
    })
}

/// Replaces the preferences of the user `id`. True if the user exists.
pub async fn save(db: &Db, id: i64, prefs: &Prefs) -> sqlx::Result<bool> {
    let json = serde_json::to_string(prefs).expect("preferences serialize");
    let saved = sqlx::query!("UPDATE users SET prefs = ? WHERE id = ?", json, id)
        .execute(db.write())
        .await?;
    Ok(saved.rows_affected() > 0)
}

#[cfg(test)]
mod tests;
