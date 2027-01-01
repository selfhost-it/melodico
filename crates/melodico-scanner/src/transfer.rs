//! Local inventory of the files that could travel with the selected libraries.
//! One item per target filename. Shared artist files have a single representative album.
mod books;
mod inspect;
mod publish;
mod references;
mod saves;
mod worker;
pub(crate) use publish::verify;
pub use publish::{Outcome, copy, retry};
pub(crate) use saves::failures_on;
pub use saves::{Failure, Saves, failures, queued, results, saves};
pub use worker::{KIND, TransferStatus, job, latest, prepare, resume};

use melodico_core::{db::Db, settings::storage::Category};
use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Cover,
    Portrait, // Old plans only. Never publish per-album portraits again.
    ArtistProfile,
    ArtistPhoto,
    Lyrics,
    Metadata,
    BookCover,
    BookMetadata,
}

impl Part {
    pub fn is_book(self) -> bool {
        matches!(self, Self::BookCover | Self::BookMetadata)
    }

    pub fn category(self) -> Category {
        match self {
            Self::Cover | Self::Portrait => Category::MusicCovers,
            Self::ArtistProfile => Category::ArtistMetadata,
            Self::ArtistPhoto => Category::ArtistPhotos,
            Self::Lyrics => Category::MusicLyrics,
            Self::Metadata => Category::MusicMetadata,
            Self::BookCover => Category::AudiobookCovers,
            Self::BookMetadata => Category::AudiobookMetadata,
        }
    }
}

/// A work identifier is private to the server. It never enters a portable file.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Item {
    pub album: i64,
    pub part: Part,
    pub id: i64,
}

/// Read a single snapshot. Keep only identifiers while inspecting a large library.
/// No audio data or provider response is held in the list.
pub async fn items(
    conn: &mut SqliteConnection,
    categories: &[Category],
) -> sqlx::Result<Vec<Item>> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT id AS album, 0 AS part, id FROM albums
         WHERE ?1 AND track_count>0 AND json_extract(override_values,'$.cover_source')='deezer'
         UNION ALL
         SELECT min(a.id), 1, r.id FROM albums a JOIN artists r ON r.id=a.album_artist_id
         WHERE ?6 AND a.track_count>0 AND r.image_ref IS NOT NULL GROUP BY r.id
         UNION ALL
         SELECT min(id), 6, album_artist_id FROM albums
         WHERE ?7 AND album_artist_id IS NOT NULL AND track_count>0 GROUP BY album_artist_id
         UNION ALL
         SELECT t.album_id, 2, t.id FROM tracks t JOIN track_lyrics l ON l.track_id=t.id
         WHERE ?2 AND t.missing_since IS NULL AND l.fingerprint=t.fingerprint AND l.retry_at IS NULL
           AND l.body IS NOT NULL
         UNION ALL
         SELECT id, 3, id FROM albums WHERE ?3 AND track_count>0
         UNION ALL
         SELECT id,4,id FROM audiobooks WHERE ?4 AND missing_since IS NULL
           AND json_extract(override_values,'$.cover_ref') IS NOT NULL
         UNION ALL
         SELECT id,5,id FROM audiobooks WHERE ?5 AND missing_since IS NULL
         ORDER BY 1, 2, 3",
    )
    .bind(categories.contains(&Category::MusicCovers))
    .bind(categories.contains(&Category::MusicLyrics))
    .bind(categories.contains(&Category::MusicMetadata))
    .bind(categories.contains(&Category::AudiobookCovers))
    .bind(categories.contains(&Category::AudiobookMetadata))
    .bind(categories.contains(&Category::ArtistPhotos))
    .bind(categories.contains(&Category::ArtistMetadata))
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(album, part, id)| Item {
            album,
            id,
            part: match part {
                0 => Part::Cover,
                1 => Part::ArtistPhoto,
                6 => Part::ArtistProfile,
                2 => Part::Lyrics,
                3 => Part::Metadata,
                4 => Part::BookCover,
                _ => Part::BookMetadata,
            },
        })
        .collect())
}

#[derive(Default, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = TransferCounts)]
pub struct Counts {
    /// Local copies that could be added, excluding existing files and suspended saves.
    pub available: u64,
    pub matching: u64,
    pub conflicts: u64,
    pub denied: u64,
    pub pending: u64,
    pub missing: u64,
    /// Instrumental recordings need no lyric file.
    pub instrumental: u64,
    pub bytes: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = TransferEstimate)]
pub struct Estimate {
    pub category: Category,
    pub counts: Counts,
}

#[derive(Debug, PartialEq, Eq)]
enum Finding {
    Available(usize),
    Denied(usize),
    Matching,
    Conflict,
    Pending,
    Missing,
}

pub async fn preview(
    db: &Db,
    root: &Path,
    data: &Path,
    categories: &[Category],
) -> sqlx::Result<Vec<Estimate>> {
    let mut totals: Vec<_> = categories
        .iter()
        .map(|&category| Estimate {
            category,
            counts: Counts::default(),
        })
        .collect();
    let mut tx = db.read().begin().await?;
    let list = items(&mut tx, categories).await?;
    if let Some(row) = totals
        .iter_mut()
        .find(|r| r.category == Category::MusicLyrics)
    {
        let (missing, instrumental) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT count(*) FILTER(WHERE l.track_id IS NULL
                      AND json_extract(t.file_tags,'$.embedded_lyrics') IS NULL),
                    count(*) FILTER(WHERE l.track_id IS NOT NULL AND l.body IS NULL)
             FROM tracks t LEFT JOIN track_lyrics l ON l.track_id=t.id
              AND l.fingerprint=t.fingerprint AND l.retry_at IS NULL
             WHERE t.missing_since IS NULL",
        )
        .fetch_one(&mut *tx)
        .await?;
        row.counts.missing = missing.cast_unsigned();
        row.counts.instrumental = instrumental.cast_unsigned();
    }
    tx.commit().await?;
    let mut planned_cover = None;
    for item in list {
        let Some(row) = totals
            .iter_mut()
            .find(|r| r.category == item.part.category())
        else {
            continue;
        };
        let c = &mut row.counts;
        let estimate =
            inspect::estimate(db, root, data, item, planned_cover == Some(item.id)).await;
        // The cover precedes the metadata of the same book in the inventory.
        if item.part == Part::BookCover
            && matches!(estimate, Ok(Finding::Available(_) | Finding::Denied(_)))
        {
            planned_cover = Some(item.id);
        }
        match estimate {
            Ok(Finding::Available(n)) => {
                c.available += 1;
                c.bytes += n as u64;
            }
            Ok(Finding::Denied(n)) => {
                c.denied += 1;
                c.bytes += n as u64;
            }
            Ok(Finding::Conflict) => c.conflicts += 1,
            Ok(Finding::Matching) => c.matching += 1,
            Ok(Finding::Pending) => c.pending += 1,
            Ok(Finding::Missing) | Err(sqlx::Error::RowNotFound) => c.missing += 1,
            Err(e) => return Err(e),
        }
    }
    Ok(totals)
}

#[cfg(test)]
mod tests;
