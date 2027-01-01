//! Storage choices are independent of lookup policy and of one another.
//! Each request patches only the categories it names.

use melodico_core::settings::storage::{Category, Destination};
use serde::{Deserialize, Deserializer};

use crate::AppState;

// Omission leaves a setting unchanged. An explicit null is an invalid choice.
pub(super) fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    let value = Option::<T>::deserialize(d)?;
    if value.is_none() {
        return Err(serde::de::Error::custom("expected a setting, found null"));
    }
    Ok(value)
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct StorageChange {
    #[serde(default, deserialize_with = "super::object::section")]
    #[schema(nullable = false)]
    pub(super) music: Option<MusicStorageChange>,
    #[serde(default, deserialize_with = "super::object::section")]
    #[schema(nullable = false)]
    pub(super) audiobooks: Option<AudiobookStorageChange>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct MusicStorageChange {
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    metadata: Option<Destination>,
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    covers: Option<Destination>,
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    lyrics: Option<Destination>,
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    artist_metadata: Option<Destination>,
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    artist_photos: Option<Destination>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AudiobookStorageChange {
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    metadata: Option<Destination>,
    #[serde(default, deserialize_with = "present")]
    #[schema(nullable = false)]
    covers: Option<Destination>,
}

impl StorageChange {
    /// Configuration controls which libraries can be changed. A temporarily unavailable
    /// configured folder stays selectable, and failed copies are handled at write time.
    pub(super) fn values(
        &self,
        state: &AppState,
    ) -> Result<Vec<(&'static str, String)>, &'static str> {
        let mut rows = Vec::new();
        if let Some(music) = &self.music {
            if state.music_dir.is_none() {
                return Err("storage.music: music folder is not configured");
            }
            for (category, choice) in [
                (Category::MusicMetadata, music.metadata),
                (Category::MusicCovers, music.covers),
                (Category::MusicLyrics, music.lyrics),
                (Category::ArtistMetadata, music.artist_metadata),
                (Category::ArtistPhotos, music.artist_photos),
            ] {
                rows.extend(choice.map(|v| category.setting(v)));
            }
            if rows.is_empty() {
                return Err("storage.music: choose at least one category");
            }
        }
        if let Some(books) = &self.audiobooks {
            if state.audiobooks_dir.is_none() {
                return Err("storage.audiobooks: audiobook folder is not configured");
            }
            if books.metadata.is_none() && books.covers.is_none() {
                return Err("storage.audiobooks: choose at least one category");
            }
            rows.extend(
                books
                    .metadata
                    .map(|v| Category::AudiobookMetadata.setting(v)),
            );
            rows.extend(books.covers.map(|v| Category::AudiobookCovers.setting(v)));
        }
        if rows.is_empty() {
            return Err("storage: choose at least one library");
        }
        Ok(rows)
    }
}
