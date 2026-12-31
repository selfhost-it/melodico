//! The endpoints of the Deezer API that melodico calls.

use serde::de::DeserializeOwned;

use super::models::{Album, AlbumSummary, Artist, Page, Track};
use super::{Deezer, Error};

impl Deezer {
    /// The albums that match `query`: `/search/album?q=`.
    pub async fn search_albums(&self, query: &str) -> Result<Vec<AlbumSummary>, Error> {
        let page: Page<_> = self
            .get_with("search/album", &[("q", query)], |p: &Page<AlbumSummary>| {
                p.data.is_empty()
            })
            .await?;
        Ok(page.data)
    }

    /// `/album/{id}`.
    pub async fn album(&self, id: u64) -> Result<Album, Error> {
        self.get(&format!("album/{id}"), &[]).await
    }

    /// The tracks of an album, every disc: `/album/{id}/tracks`, every page.
    pub async fn album_tracks(&self, id: u64) -> Result<Vec<Track>, Error> {
        self.every_page(&format!("album/{id}/tracks")).await
    }

    /// Every item of the list at `path`, 500 a page (`limit`, `index`) until its `total`. A list
    /// that ends before its `total` is an error, so a part is never taken for the whole.
    pub(super) async fn every_page<T: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<Vec<T>, Error> {
        let mut items = Vec::new();
        loop {
            let index = items.len().to_string();
            let page: Page<T> = self
                .get(path, &[("limit", "500"), ("index", &index)])
                .await?;
            let empty = page.data.is_empty();
            items.extend(page.data);
            if items.len() >= page.total {
                return Ok(items);
            }
            if empty {
                return Err(Error::Invalid(format!(
                    "Deezer sent {} of the {} items of {path}",
                    items.len(),
                    page.total
                )));
            }
        }
    }

    /// `/artist/{id}`.
    pub async fn artist(&self, id: u64) -> Result<Artist, Error> {
        self.get(&format!("artist/{id}"), &[]).await
    }

    /// The artists that match `query`: `/search/artist?q=`.
    pub async fn search_artists(&self, query: &str) -> Result<Vec<Artist>, Error> {
        let page: Page<_> = self
            .get_with("search/artist", &[("q", query)], |p: &Page<Artist>| {
                p.data.is_empty()
            })
            .await?;
        Ok(page.data)
    }
}
