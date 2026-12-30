//! Preferences of the interface, per user, so a user finds them on every device. Their
//! types are the schema: a value or a key that is not known is refused. Stored as JSON in
//! `users.prefs`; a key missing there takes its default. The volume stays in the browser. See
//! docs/auth.md, "Profile and preferences".

use serde::{Deserialize, Serialize};

use crate::access::Quality;
use crate::db::Db;

/// The preferences of a user.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each switch in the preferences is independent"
)]
pub struct Prefs {
    pub accent: Accent,
    pub cover_size: CoverSize,
    pub album_view: AlbumView,
    pub album_favorites_first: bool,
    /// The view of the Artists page, grid or list as on Albums.
    pub artist_view: AlbumView,
    pub book_view: AlbumView,
    /// The visible columns of the tracks table.
    pub tracks_columns: Columns,
    pub language: Language,
    pub nav_collapsed: bool,
    /// The background takes the color of the cover.
    pub ambient: bool,
    pub stream_quality: Quality,
    pub replay_gain: ReplayGainMode,
    pub gapless: bool,
    #[schema(schema_with = Crossfade::schema)]
    pub crossfade: Crossfade,
    pub listening_stats: bool,
    /// Exclusive upper bound for Home rhythm and week, set by the server.
    pub listening_stats_off_at: Option<i64>,
    #[schema(schema_with = BookSpeed::schema)]
    pub book_speed: BookSpeed,
    #[schema(schema_with = SkipBack::schema)]
    pub book_skip_back: SkipBack,
    #[schema(schema_with = SkipForward::schema)]
    pub book_skip_forward: SkipForward,
    pub book_auto_finish: bool,
}

impl Default for Prefs {
    /// The defaults of the design.
    fn default() -> Self {
        Prefs {
            accent: Accent::default(),
            cover_size: CoverSize::default(),
            album_view: AlbumView::default(),
            album_favorites_first: false,
            artist_view: AlbumView::default(),
            book_view: AlbumView::default(),
            tracks_columns: Columns::default(),
            language: Language::default(),
            nav_collapsed: false,
            ambient: true,
            stream_quality: Quality::Original,
            replay_gain: ReplayGainMode::default(),
            gapless: true,
            crossfade: Crossfade::DEFAULT,
            listening_stats: true,
            listening_stats_off_at: None,
            book_speed: BookSpeed::DEFAULT,
            book_skip_back: SkipBack::DEFAULT,
            book_skip_forward: SkipForward::DEFAULT,
            book_auto_finish: true,
        }
    }
}

// The player offers discrete numeric choices. Keep validation and the API schema in sync.
macro_rules! playback_choice {
    ($name:ident, $number:ty, $kind:ident, $default:expr, $values:expr) => {
        #[derive(Clone, Copy, Debug, PartialEq, Serialize)]
        pub struct $name($number);

        impl $name {
            const DEFAULT: Self = Self($default);
            const VALUES: &'static [$number] = &$values;

            fn schema() -> utoipa::openapi::schema::Object {
                use utoipa::openapi::schema::{ObjectBuilder, Type};
                ObjectBuilder::new()
                    .schema_type(Type::$kind)
                    .default(Some(Self::DEFAULT.0.into()))
                    .enum_values(Some(Self::VALUES.iter().copied()))
                    .build()
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = <$number>::deserialize(deserializer)?;
                if Self::VALUES.contains(&value) {
                    Ok(Self(value))
                } else {
                    Err(serde::de::Error::custom(concat!(
                        "invalid ",
                        stringify!($name)
                    )))
                }
            }
        }
    };
}

playback_choice!(Crossfade, u8, Integer, 0, [0, 3, 6, 10]);
playback_choice!(BookSpeed, f64, Number, 1.0, [0.8, 1.0, 1.2, 1.5, 2.0]);
playback_choice!(SkipBack, u8, Integer, 15, [10, 15, 30]);
playback_choice!(SkipForward, u8, Integer, 30, [15, 30, 60]);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainMode {
    Off,
    Track,
    #[default]
    Album,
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

/// Replaces the preferences and returns the values actually stored, if the user exists.
pub async fn save(db: &Db, id: i64, mut prefs: Prefs) -> sqlx::Result<Option<Prefs>> {
    let mut tx = db.begin_write().await?;
    let Some(row) = sqlx::query!(
        r#"SELECT prefs, unixepoch() AS "now!: i64" FROM users WHERE id = ?"#,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };
    prefs.listening_stats_off_at = if prefs.listening_stats {
        None
    } else {
        let old = parse(&row.prefs, id);
        if old.listening_stats {
            Some(row.now)
        } else {
            old.listening_stats_off_at
        }
    };
    let json = serde_json::to_string(&prefs).expect("preferences serialize");
    sqlx::query!("UPDATE users SET prefs = ? WHERE id = ?", json, id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(prefs))
}

#[cfg(test)]
mod tests;
