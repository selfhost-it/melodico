//! Optional artwork for an interactive album import.
use super::{Album, AppState, covers, imports};
use melodico_scanner::covers::Cover;

/// The artist of the Deezer `album`, with its picture saved in the archive when Deezer has one. The
/// picture is an extra: a failure to read it is logged.
pub(super) async fn artist(state: &AppState, album: &Album) -> (imports::Artist, Option<String>) {
    let picture = match state.deezer.artist(album.artist.id).await {
        Ok(artist) => state.deezer.picture(&artist).await,
        Err(e) => Err(e),
    };
    let hash = match picture {
        Ok(Some(path)) => crate::images::hash_file(path).await.ok(),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "Deezer import: the picture of the artist cannot be read");
            None
        }
    };
    (
        imports::Artist {
            name: album.artist.name.trim().to_owned(),
            deezer_id: i64::try_from(album.artist.id).unwrap_or(i64::MAX),
            picture: hash.is_some(),
        },
        hash,
    )
}

/// The cover of the Deezer `album` from the archive, with its hash and dominant color; none when
/// Deezer has none, or it cannot be read (logged).
pub(super) async fn cover(state: &AppState, album: &Album) -> Option<Cover> {
    let file = match state.deezer.cover(album).await {
        Ok(file) => file?,
        Err(e) => {
            tracing::warn!(error = %e, "Deezer import: the cover cannot be read");
            return None;
        }
    };
    let reference = album.id.to_string();
    tokio::task::spawn_blocking(move || {
        let read = std::fs::read(file).map_err(|e| e.to_string());
        covers::found("deezer", &reference, read)
    })
    .await
    .ok()
    .flatten()
}
