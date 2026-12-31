//! The local archive of Deezer data in `data_dir/deezer`: the raw JSON of albums (with their
//! tracks) and artists, album covers and artist pictures. A saved item is read from its file and
//! Deezer is not called again; a file that cannot be read is downloaded again. See docs/deezer.md.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use melodico_core::metrics::caches::Reuse;
use melodico_core::metrics::providers::{Call, Operation, Outcome};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use super::models::{Album, Artist, Page, Track};
use super::{Deezer, Error, check_status, enabled};
use crate::files::{ends, is_jpeg, read_json, write_atomic};

/// The largest image melodico downloads from Deezer.
const MAX_IMAGE: usize = 10 << 20;

/// The archive. Clones share the client.
#[derive(Clone, Debug)]
pub struct Archive {
    pub(super) deezer: Deezer,
    dir: PathBuf,
}

impl Archive {
    /// The archive in `dir` (`data_dir/deezer`), filled through `deezer`.
    pub fn new(deezer: Deezer, dir: PathBuf) -> Self {
        Self { deezer, dir }
    }

    /// The album `id` and its tracks, every disc. Saved in `albums/{id}.json`: the answer of
    /// `/album/{id}` with `tracks` replaced by every page of `/album/{id}/tracks`, as
    /// `{"data": [...], "total": n}`. A track list shorter than its `total` is an error.
    pub async fn album(&self, id: u64) -> Result<(Album, Vec<Track>), Error> {
        if let Some(saved) = self.saved_album(id).await {
            return Ok(saved);
        }
        let file = self.album_file(id);
        let Value::Object(mut raw) = self.deezer.get(&format!("album/{id}"), &[]).await? else {
            return Err(Error::Invalid("the album is not a JSON object".to_owned()));
        };
        // The tracks of /album/{id} stop at 25: the full list replaces them.
        let tracks: Vec<Value> = self
            .deezer
            .every_page(&format!("album/{id}/tracks"))
            .await?;
        raw.insert(
            "tracks".to_owned(),
            json!({"data": tracks, "total": tracks.len()}),
        );
        let raw = Value::Object(raw);
        let album = album_from(&raw).map_err(|e| Error::Invalid(e.to_string()))?;
        write_atomic(&file, &raw.to_string().into_bytes())
            .await
            .map_err(Error::Storage)?;
        Ok(album)
    }

    /// The album `id` and its tracks if the archive has them; Deezer is not called.
    pub async fn saved_album(&self, id: u64) -> Option<(Album, Vec<Track>)> {
        read_json(&self.album_file(id), album_from)
            .await
            .inspect(|_| Reuse::Hit.metadata())
    }

    fn album_file(&self, id: u64) -> PathBuf {
        self.dir.join("albums").join(format!("{id}.json"))
    }

    /// The artist `id`, saved in `artists/{id}.json`.
    pub async fn artist(&self, id: u64) -> Result<Artist, Error> {
        let file = self.artist_file(id);
        if let Some(saved) = self.saved_artist(id).await {
            return Ok(saved);
        }
        let raw: Value = self.deezer.get(&format!("artist/{id}"), &[]).await?;
        let artist = Artist::deserialize(&raw).map_err(|e| Error::Invalid(e.to_string()))?;
        write_atomic(&file, &raw.to_string().into_bytes())
            .await
            .map_err(Error::Storage)?;
        Ok(artist)
    }

    /// The artist `id` if the archive has it; Deezer is not called.
    pub async fn saved_artist(&self, id: u64) -> Option<Artist> {
        read_json(&self.artist_file(id), |raw| Artist::deserialize(raw))
            .await
            .inspect(|_| Reuse::Hit.metadata())
    }

    /// The artists that match `query` (`/search/artist?q=`), each saved as `artist(id)` saves it,
    /// so its picture can be shown and chosen without asking Deezer for the artist again.
    pub async fn find_artists(&self, query: &str) -> Result<Vec<Artist>, Error> {
        let page: Page<Value> = self
            .deezer
            .get_with("search/artist", &[("q", query)], |page: &Page<Value>| {
                page.data.is_empty()
            })
            .await?;
        let mut found = Vec::new();
        for raw in page.data {
            let Ok(artist) = Artist::deserialize(&raw) else {
                continue;
            };
            write_atomic(&self.artist_file(artist.id), &raw.to_string().into_bytes())
                .await
                .map_err(Error::Storage)?;
            found.push(artist);
        }
        Ok(found)
    }

    fn artist_file(&self, id: u64) -> PathBuf {
        self.dir.join("artists").join(format!("{id}.json"))
    }

    /// The file of the cover of `album` (`cover_xl`, 1000×1000), saved in
    /// `covers/{album_id}.jpg`; `None` for an album without a cover.
    pub async fn cover(&self, album: &Album) -> Result<Option<PathBuf>, Error> {
        let file = self.dir.join("covers").join(format!("{}.jpg", album.id));
        self.image(file, album.cover_xl.as_deref()).await
    }

    /// The file of the picture of `artist` (`picture_xl`), saved in `artists/{id}.jpg`;
    /// `None` for an artist without a picture.
    pub async fn picture(&self, artist: &Artist) -> Result<Option<PathBuf>, Error> {
        let file = self.dir.join("artists").join(format!("{}.jpg", artist.id));
        self.image(file, artist.picture_xl.as_deref()).await
    }

    /// `file`, downloaded from `url` unless it holds a JPEG image already.
    async fn image(&self, file: PathBuf, url: Option<&str>) -> Result<Option<PathBuf>, Error> {
        let Some(url) = url.filter(|url| !url.is_empty()) else {
            return Ok(None);
        };
        if saved_jpeg(&file).await {
            return Ok(Some(file));
        }
        let bytes = self.deezer.download(url).await?;
        if !is_jpeg(&bytes) {
            return Err(Error::Invalid("the image is not a JPEG".to_owned()));
        }
        write_atomic(&file, &bytes).await.map_err(Error::Storage)?;
        Ok(Some(file))
    }
}

impl Deezer {
    /// The body of `url`, an image that Deezer named, at most [`MAX_IMAGE`] bytes. It counts in
    /// the rate limit, like a request to the API.
    async fn download(&self, url: &str) -> Result<Vec<u8>, Error> {
        if !enabled(&self.db).await {
            return Err(Error::Disabled);
        }
        let url = Url::parse(url).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut call = Call::new(Operation::DeezerImport);
        {
            let _wait = call.operation().throttle();
            self.limiter.acquire().await;
        }
        call.start();
        let mut response = self
            .http
            .get(url)
            .send()
            .await
            .inspect_err(|e| crate::network(&mut call, e))
            .map_err(Error::network)?;
        check_status(response.status(), &mut call)?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .inspect_err(|e| crate::network(&mut call, e))
            .map_err(Error::network)?
        {
            if bytes.len() + chunk.len() > MAX_IMAGE {
                call.end(Outcome::Invalid);
                return Err(Error::Invalid("the image is larger than 10 MiB".to_owned()));
            }
            bytes.extend_from_slice(&chunk);
        }
        call.end(if is_jpeg(&bytes) {
            Outcome::Ok
        } else {
            Outcome::Invalid
        });
        Ok(bytes)
    }
}

/// The album and the tracks of a saved album.
fn album_from(raw: &Value) -> Result<(Album, Vec<Track>), serde_json::Error> {
    let album = Album::deserialize(raw)?;
    let tracks = Vec::<Track>::deserialize(&raw["tracks"]["data"])?;
    Ok((album, tracks))
}

/// Whether `file` holds a JPEG image.
async fn saved_jpeg(file: &Path) -> bool {
    match ends(file).await {
        Ok(ends) if is_jpeg(&ends) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        _ => {
            tracing::warn!(file = %file.display(), "Deezer archive: damaged image, downloading it again");
            false
        }
    }
}
