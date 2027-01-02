//! Step 2 of the import: the data of the album of the library against those of the Deezer
//! album chosen in step 1, each field with what the import would make of it in the mode chosen, and
//! the two covers. Nothing is saved but the Deezer archive; the import (`super::import`) writes the
//! fields this table changes. See docs/deezer.md.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::library::albums::{self, AlbumPage};
use melodico_media::images;
use melodico_providers::deezer::Error;
use melodico_providers::deezer::models::Album;
use melodico_scanner::covers::{self, Saved};
use serde::{Deserialize, Serialize};

use super::deezer_error;
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::images::loader;

/// What the data of Deezer do to the data of the files.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = DeezerMode)]
pub(crate) enum Mode {
    /// "Sostituisci con Deezer": a value of Deezer replaces the one of the files.
    #[default]
    Replace,
    /// "Completa solo i campi vuoti": Deezer fills only the fields that the files leave empty.
    Fill,
}

/// The request of a preview.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerPreviewRequest)]
pub(crate) struct PreviewRequest {
    /// The Deezer album chosen in step 1.
    deezer_album_id: u64,
    /// `replace` when absent.
    #[serde(default)]
    mode: Mode,
}

/// A row of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = DeezerFieldName)]
pub(crate) enum Name {
    Title,
    /// The artist of the album.
    Artist,
    /// ISO 8601, as precise as known; the year when the files give no date.
    ReleaseDate,
    Label,
    /// The names, in alphabetical order, separated by ", ".
    Genres,
    /// The files of the album, and the tracks of Deezer.
    TrackCount,
}

/// What the import makes of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = DeezerOutcome)]
pub(crate) enum Outcome {
    /// "Uguale": the library, Deezer and the result agree.
    Same,
    /// "Resta il tuo": the library value stays.
    Kept,
    /// "Sostituito": the result replaces the current library value.
    Replaced,
    /// "Aggiunto": the result fills a field that is currently empty.
    Added,
}

/// A row of the table "Campo | In libreria | Da Deezer | Risultato".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerField)]
pub(crate) struct Row {
    pub(super) field: Name,
    /// "In libreria": the current value, including any previous import. Null when empty.
    file: Option<String>,
    /// "Da Deezer"; null when Deezer has none.
    deezer: Option<String>,
    /// "Risultato": the value after the import.
    result: Option<String>,
    pub(super) outcome: Outcome,
}

impl Row {
    /// The API retains the key `file` for the left column. In previews it
    /// includes any active override, just like the adjacent cover.
    fn compare_result(&mut self, planned: Row) {
        let result = planned.result;
        self.outcome = match (&self.file, &result) {
            _ if self.file == result && planned.deezer == result => Outcome::Same,
            _ if self.file == result => Outcome::Kept,
            (None, Some(_)) => Outcome::Added,
            _ => Outcome::Replaced,
        };
        self.result = result;
    }
}

/// The size of a cover, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerCoverSize)]
pub(crate) struct Size {
    width: u32,
    height: u32,
}

/// The preview of step 2.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerPreview)]
pub(crate) struct Preview {
    /// Opaque revision of the album files and the selected Deezer edition.
    revision: String,
    deezer_album_id: u64,
    mode: Mode,
    /// Title, artist, release date, label, genres and number of tracks, in this order.
    fields: Vec<Row>,
    /// "Copertina in libreria": the cover the album has now; null without one.
    file_cover: Option<Size>,
    /// The cover of Deezer (`GET /api/deezer/albums/{id}/cover`); null when Deezer has none.
    deezer_cover: Option<Size>,
}

/// `POST /api/albums/{id}/deezer/preview`: the data of the album `id` against those of the Deezer
/// album, in the mode asked for. The album, its artist and its cover are read from the Deezer
/// archive, or downloaded into it.
#[utoipa::path(
    post,
    path = "/api/albums/{id}/deezer/preview",
    operation_id = "deezer_preview",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = PreviewRequest,
    responses((status = 200, description = "OK", body = Preview),
              (status = 409, description = "Resolve the album metadata conflict first"))
)]
pub(crate) async fn preview(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<PreviewRequest>,
) -> Result<Json<Preview>, ApiError> {
    let mut album = albums::album(&state.db, user.user_id, id).await?;
    let comparison = super::comparison(&state, id, request.deezer_album_id).await?;
    let (mut deezer, tracks) = state
        .deezer
        .album(request.deezer_album_id)
        .await
        .map_err(not_found)?;
    let (artist, cover) = tokio::join!(
        state.deezer.artist(deezer.artist.id),
        state.deezer.cover(&deezer)
    );
    // The artist and the cover are extras: without them the table still stands.
    if let Err(e) = artist {
        tracing::warn!(error = %e, "Deezer preview: the artist cannot be read");
    }
    let deezer_cover = match cover {
        Ok(Some(file)) => size_of(move || std::fs::read(file)).await,
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "Deezer preview: the Deezer cover cannot be read");
            None
        }
    };
    // A new import replaces all overrides. Calculate the same result as import()
    // from the tags, but describe the change from what the listener sees now.
    let mut rows = fields(&album, &deezer, tracks.len(), request.mode);
    before_import(&state.db, &mut album, comparison.previous.as_ref()).await?;
    // Keep Deezer's spelling in its column. The import links artists and genres
    // by normalized name, so the resulting display names may differ.
    melodico_scanner::links::display_names(
        &state.db,
        &mut deezer.artist.name,
        deezer.genres.iter_mut().map(|g| &mut g.name).collect(),
    )
    .await
    .map_err(ApiError::internal)?;
    let planned = fields(&album, &deezer, tracks.len(), request.mode);
    for (row, next) in rows.iter_mut().zip(planned) {
        row.compare_result(next);
    }
    Ok(Json(Preview {
        revision: comparison.revision,
        deezer_album_id: request.deezer_album_id,
        mode: request.mode,
        fields: rows,
        file_cover: file_cover(&state, id).await?,
        deezer_cover,
    }))
}

/// Remove only the previous provider layer from the comparison. Other
/// values, including manual corrections after the last import, stay visible.
pub(super) async fn before_import(
    db: &melodico_core::db::Db,
    album: &mut AlbumPage,
    previous: Option<&melodico_scanner::portable::State>,
) -> Result<(), ApiError> {
    if album.deezer_id.is_none() {
        return Ok(());
    }
    let Some(state) = previous else {
        albums::from_files(db, album).await?;
        return Ok(());
    };
    let mut original = album.clone();
    albums::from_files(db, &mut original).await?;
    let imported = |key: &str| state.visible["album"][key]["source"] == "deezer";
    if imported("title") {
        album.title = original.title;
    }
    if imported("artists") {
        album.artist = original.artist;
        album.artist_id = original.artist_id;
    }
    if imported("year") {
        album.year = original.year;
    }
    if imported("releaseDate") {
        album.release_date = original.release_date;
    }
    if imported("label") {
        album.label = original.label;
    }
    if imported("genres") {
        album.genres = original.genres;
    }
    Ok(())
}

/// 404 for an album that Deezer does not have, else as `deezer_error`.
pub(super) fn not_found(e: Error) -> ApiError {
    match e {
        Error::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", e.to_string()),
        e => deezer_error(e),
    }
}

/// The size of the cover the album `id` has now; none without one, or when its image cannot be read.
async fn file_cover(state: &AppState, id: i64) -> Result<Option<Size>, ApiError> {
    let saved = covers::album(&state.db, id)
        .await
        .map_err(ApiError::internal)?;
    let Some(Saved {
        folder,
        source,
        reference: Some(reference),
        hash: Some(hash),
    }) = saved
    else {
        return Ok(None);
    };
    Ok(size_of(loader(state, folder, source, reference, hash)).await)
}

/// The size of the image that `read` gives, from its header; none when it cannot be read.
async fn size_of(read: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static) -> Option<Size> {
    let size = tokio::task::spawn_blocking(move || {
        let bytes = read().map_err(|e| e.to_string())?;
        images::dimensions(&bytes).map_err(|e| e.to_string())
    })
    .await;
    match size {
        Ok(Ok((width, height))) => Some(Size { width, height }),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "Deezer preview: a cover that cannot be read");
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "Deezer preview: reading a cover failed");
            None
        }
    }
}

/// The rows of the table, from the album of the library and the Deezer `album` with its number of
/// `tracks`.
pub(super) fn fields(album: &AlbumPage, deezer: &Album, tracks: usize, mode: Mode) -> Vec<Row> {
    let date = album
        .release_date
        .clone()
        .or_else(|| album.year.map(|year| year.to_string()));
    // Deezer writes an unknown date as zeros.
    let deezer_date = deezer
        .release_date
        .clone()
        .filter(|date| !date.starts_with("0000"));
    vec![
        field(
            Name::Title,
            Some(album.title.clone()),
            Some(deezer.title.clone()),
            mode,
        ),
        field(
            Name::Artist,
            album.artist.clone(),
            Some(deezer.artist.name.clone()),
            mode,
        ),
        field(Name::ReleaseDate, date, deezer_date, mode),
        field(Name::Label, album.label.clone(), deezer.label.clone(), mode),
        field(
            Name::Genres,
            genres(album.genres.iter().map(|g| g.name.as_str())),
            genres(deezer.genres.iter().map(|g| g.name.as_str())),
            mode,
        ),
        // The import never changes the files, so their number stays whatever the mode.
        field(
            Name::TrackCount,
            Some(album.track_count.to_string()),
            Some(tracks.to_string()),
            Mode::Fill,
        ),
    ]
}

/// A row: a value of Deezer replaces the one of the files in `Replace` mode, and fills an empty one
/// in both modes; without a value of Deezer, the one of the files stays.
fn field(name: Name, file: Option<String>, deezer: Option<String>, mode: Mode) -> Row {
    let clean =
        |value: Option<String>| value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let (file, deezer) = (clean(file), clean(deezer));
    let outcome = match (&file, &deezer) {
        _ if file == deezer => Outcome::Same,
        (None, Some(_)) => Outcome::Added,
        (Some(_), Some(_)) if mode == Mode::Replace => Outcome::Replaced,
        _ => Outcome::Kept,
    };
    let result = match outcome {
        Outcome::Replaced | Outcome::Added => deezer.clone(),
        Outcome::Same | Outcome::Kept => file.clone(),
    };
    Row {
        field: name,
        file,
        deezer,
        result,
        outcome,
    }
}

/// The genres in alphabetical order, each once, separated by ", "; none without any.
fn genres<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut names: Vec<&str> = names.map(str::trim).filter(|n| !n.is_empty()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by_key(|n| n.to_lowercase());
    (!names.is_empty()).then(|| names.join(", "))
}

#[cfg(test)]
mod tests;
