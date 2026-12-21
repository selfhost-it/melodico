use super::{Archive, Fetch};
use crate::{
    files,
    openlibrary::{Error, MAX_IMAGE_BYTES, raw},
};
use melodico_core::books::model::Author;
use std::path::{Path, PathBuf};

impl Archive {
    pub fn cover_file(&self, id: i64) -> PathBuf {
        self.dir.join(format!("covers/{id}.jpg"))
    }

    pub async fn cover(&self, id: i64) -> Result<Option<PathBuf>, Error> {
        if id <= 0 {
            return Ok(None);
        }
        let file = self.cover_file(id);
        let path = format!("b/id/{id}-L.jpg");
        let _lock = self.lock(&file).await;
        if files::ends(&file)
            .await
            .is_ok_and(|bytes| files::is_jpeg(&bytes))
        {
            return Ok(Some(file));
        }
        if let Some(bytes) = self.client.get_image(&path).await?
            && files::is_jpeg(&bytes)
        {
            files::write_atomic(&file, &bytes)
                .await
                .map_err(Error::Storage)?;
            Ok(Some(file))
        } else {
            tracing::warn!(path, "missing or invalid Open Library image");
            Ok(None)
        }
    }

    pub async fn photo(&self, author: &Author) -> Result<Option<PathBuf>, Error> {
        self.author_photo(author, Fetch::Saved, |path, _| Some(path.to_owned()))
            .await
    }

    /// Check the full photo before replacing the archive file, including on a fresh
    /// request for the same photo ID. Only a provider 404 means there is no photo.
    pub async fn author_photo<T: Send + 'static>(
        &self,
        author: &Author,
        fetch: Fetch,
        decode: fn(&Path, &[u8]) -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let (kind, id) = if let Some(id) = author.photo_ids.iter().find(|id| **id > 0) {
            ("id", id.to_string())
        } else {
            ("olid", raw::required(raw::id(&author.id, 'A'))?)
        };
        let file = self.dir.join(format!("photos/{id}.jpg"));
        let _lock = self.lock(&file).await;
        let check = |bytes: Vec<u8>| {
            let path = file.clone();
            tokio::task::spawn_blocking(move || {
                if !files::is_jpeg(&bytes) {
                    return None;
                }
                decode(&path, &bytes).map(|value| (value, bytes))
            })
        };
        if fetch == Fetch::Saved
            && tokio::fs::metadata(&file)
                .await
                .is_ok_and(|m| m.len() <= MAX_IMAGE_BYTES as u64)
            && let Ok(bytes) = tokio::fs::read(&file).await
            && let Ok(Some((value, _))) = check(bytes).await
        {
            return Ok(Some(value));
        }
        let path = format!("a/{kind}/{id}-L.jpg");
        let Some(bytes) = self.client.get_image(&path).await? else {
            return Ok(None);
        };
        let (value, bytes) = check(bytes)
            .await
            .map_err(|e| Error::Storage(e.to_string()))?
            .ok_or_else(|| Error::Invalid("invalid author photo".into()))?;
        files::write_atomic(&file, &bytes)
            .await
            .map_err(Error::Storage)?;
        Ok(Some(value))
    }
}
