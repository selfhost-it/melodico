use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::AudiobookProgress;

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudiobookStatus {
    NotStarted,
    InProgress,
    Finished,
}

#[derive(Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AudiobookSort {
    #[default]
    Title,
    Author,
    Recent,
    Added,
    Duration,
    /// Unfinished listens, new books, then finished listens.
    Home,
}

#[derive(Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AudiobookQuery {
    #[param(inline)]
    pub status: Option<AudiobookStatus>,
    #[param(inline)]
    pub sort: Option<AudiobookSort>,
    pub q: Option<String>,
    pub narrator: Option<String>,
    /// Books crediting this author, in any position.
    pub author_id: Option<i64>,
    /// Books in the same series or crediting the first author of this book, including itself.
    pub related_to: Option<i64>,
    pub limit: Option<u16>,
    pub offset: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AudiobookKind {
    M4b,
    Files,
}

#[derive(Serialize, ToSchema)]
pub struct Audiobook {
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    /// Author IDs in the same order as `authors`.
    pub author_ids: Vec<i64>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub year: Option<i64>,
    pub genre: Option<String>,
    pub description: Option<String>,
    pub cover_hash: Option<String>,
    /// The cover's dominant color as #rrggbb.
    pub dominant_color: Option<String>,
    /// The dominant color darkened as needed for light text.
    pub ambient_color: Option<String>,
    pub format_summary: Option<String>,
    pub kind: AudiobookKind,
    pub added_at: i64,
    pub duration_ms: i64,
    pub chapter_count: i64,
    pub favorite: bool,
    pub rating: Option<i64>,
    pub status: AudiobookStatus,
    pub progress: Option<AudiobookProgress>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookPage {
    pub items: Vec<Audiobook>,
    pub total: i64,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookPublication {
    pub work_id: Option<String>,
    pub edition_id: Option<String>,
    pub publishers: Vec<String>,
    pub isbn: Vec<String>,
    pub languages: Vec<String>,
    pub genres: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookDetail {
    /// Public bibliographic details, also available after an offline rebuild.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publication: Option<AudiobookPublication>,
    pub import: Option<AudiobookImport>,
    pub book: Audiobook,
    /// Relative to the audiobook root. Empty for the root itself.
    pub folder: String,
    pub files: Vec<AudiobookFile>,
    pub chapters: Vec<AudiobookChapter>,
}

#[derive(Serialize, ToSchema)]
pub struct AudiobookFile {
    /// Relative source for streaming a download from this catalogue snapshot.
    #[serde(skip)]
    pub path: String,
    pub id: i64,
    pub ord: i64,
    pub name: String,
    pub duration_ms: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AudiobookChapter {
    pub idx: i64,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub file_id: i64,
    pub file_offset_ms: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AudiobookImport {
    pub provider: String,
    pub work_id: String,
    pub work_title: String,
    pub edition_id: Option<String>,
    pub mode: String,
    pub use_cover: bool,
    /// True when the current cover came from the import, even if a file cover also exists.
    pub cover_imported: bool,
    pub imported_at: i64,
    pub fetched_at: i64,
}
