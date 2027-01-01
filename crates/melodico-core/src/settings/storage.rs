//! Each category has its own setting so saving one choice leaves the rest untouched.
//! These destinations apply to new writes. Reading local files is independent of them.

use serde::{Deserialize, Serialize};
use sqlx::SqliteConnection;
use tokio::sync::OwnedRwLockReadGuard;

use crate::db::Db;

/// Keep this permit inside the blocking file operation, even if its caller is cancelled.
#[must_use]
pub struct AlbumPermit {
    _guard: OwnedRwLockReadGuard<()>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case", try_from = "String")]
#[schema(as = StorageDestination)]
pub enum Destination {
    #[default]
    Data,
    Album,
}

impl TryFrom<String> for Destination {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "data" => Ok(Self::Data),
            "album" => Ok(Self::Album),
            _ => Err("expected data or album"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = StorageCategory)]
pub enum Category {
    MusicMetadata,
    MusicCovers,
    MusicLyrics,
    ArtistMetadata,
    ArtistPhotos,
    AudiobookMetadata,
    AudiobookCovers,
}

impl Category {
    fn key(self) -> &'static str {
        match self {
            Self::MusicMetadata => "storage.music.metadata",
            Self::MusicCovers => "storage.music.covers",
            Self::MusicLyrics => "storage.music.lyrics",
            Self::ArtistMetadata => "storage.music.artist_metadata",
            Self::ArtistPhotos => "storage.music.artist_photos",
            Self::AudiobookMetadata => "storage.audiobooks.metadata",
            Self::AudiobookCovers => "storage.audiobooks.covers",
        }
    }

    /// Missing and invalid settings can never turn on writes to a library folder.
    pub async fn read(self, connection: &mut SqliteConnection) -> sqlx::Result<Destination> {
        Ok(super::value_on(connection, self.key())
            .await?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    /// Check the current destination just before writing a library file. A change
    /// via [`super::save`] waits until this permit is dropped. Acquire outside any
    /// database transaction, after remote lookups and local reads have completed.
    pub async fn album_permit(self, db: &Db) -> sqlx::Result<Option<AlbumPermit>> {
        let guard = db.storage_writes.clone().read_owned().await;
        let destination = self.read(db.read().acquire().await?.as_mut()).await?;
        Ok((destination == Destination::Album).then_some(AlbumPermit { _guard: guard }))
    }

    /// A row for [`super::save`], which saves all changed categories in a single transaction.
    pub fn setting(self, destination: Destination) -> (&'static str, String) {
        (self.key(), serde_json::json!(destination).to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StorageSettings {
    pub music: MusicStorage,
    pub audiobooks: AudiobookStorage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MusicStorage {
    pub metadata: Destination,
    pub covers: Destination,
    pub lyrics: Destination,
    pub artist_metadata: Destination,
    pub artist_photos: Destination,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AudiobookStorage {
    pub metadata: Destination,
    pub covers: Destination,
}

pub async fn load(conn: &mut SqliteConnection) -> sqlx::Result<StorageSettings> {
    Ok(StorageSettings {
        music: MusicStorage {
            metadata: Category::MusicMetadata.read(conn).await?,
            covers: Category::MusicCovers.read(conn).await?,
            lyrics: Category::MusicLyrics.read(conn).await?,
            artist_metadata: Category::ArtistMetadata.read(conn).await?,
            artist_photos: Category::ArtistPhotos.read(conn).await?,
        },
        audiobooks: AudiobookStorage {
            metadata: Category::AudiobookMetadata.read(conn).await?,
            covers: Category::AudiobookCovers.read(conn).await?,
        },
    })
}

#[cfg(test)]
mod tests;
