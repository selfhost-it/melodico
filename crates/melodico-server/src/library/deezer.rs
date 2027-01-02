//! Metadata from Deezer: the search of an album of the library on Deezer, step 1 of the
//! import; step 2, the comparison of the data, is in `preview`; step 3, the matching of the tracks,
//! in `matching`; step 4, the import and "Restore from files", in `import`. The covers of the albums
//! found are in `crate::images`. See docs/deezer.md.

pub(crate) mod artist;
pub(crate) mod import;
pub(crate) mod matching;
pub(crate) mod preview;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::library::albums::{self, AlbumPage};
use melodico_providers::deezer::{Error, Found, Local};
use melodico_scanner::{covers, portable};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// The longest query sent to Deezer, in characters.
const MAX_QUERY: usize = 200;

/// The request of a search.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerSearchRequest)]
pub(crate) struct SearchRequest {
    /// The words, a Deezer album id or a link `deezer.com/(xx/)album/<id>`. Empty or absent: the
    /// artist and the title of the album, or the name of its folder.
    #[serde(default)]
    q: Option<String>,
}

/// The albums found.
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerSearch)]
pub(crate) struct Search {
    /// The query sent: the one asked for, or the default.
    query: String,
    /// The tracks of the album of the library, which `same_durations` counts from.
    tracks: u32,
    /// The best match first.
    results: Vec<Found>,
}

/// `POST /api/albums/{id}/deezer/search`: the albums of Deezer that the query finds, each with its
/// match with the album `id` ("Corrispondenza").
#[utoipa::path(
    post,
    path = "/api/albums/{id}/deezer/search",
    operation_id = "deezer_search",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = SearchRequest,
    responses((status = 200, description = "OK", body = Search),
              (status = 409, description = "Resolve the album metadata conflict first"))
)]
pub(crate) async fn search(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<SearchRequest>,
) -> Result<Json<Search>, ApiError> {
    let album = albums::album(&state.db, user.user_id, id).await?;
    {
        let mut conn = state
            .db
            .read()
            .acquire()
            .await
            .map_err(ApiError::internal)?;
        if let Some(previous) = portable::load(&mut conn, id)
            .await
            .map_err(ApiError::internal)?
        {
            ensure_editable(&previous)?;
        }
    }
    let query = request.q.as_deref().map_or_default(str::trim);
    if query.chars().count() > MAX_QUERY {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            "the query is longer than 200 characters",
        ));
    }
    let query = if query.is_empty() {
        default_query(&album)
    } else {
        query.to_owned()
    };
    let local = local(album);
    let tracks = u32::try_from(local.durations.len()).unwrap_or(u32::MAX);
    let results = state
        .deezer
        .find(&query, &local)
        .await
        .map_err(deezer_error)?;
    Ok(Json(Search {
        query,
        tracks,
        results,
    }))
}

/// The artist and the title of `album`, or the name of its folder when the files name no artist.
pub(crate) fn default_query(album: &AlbumPage) -> String {
    match &album.artist {
        Some(artist) => format!("{artist} {}", album.title),
        None => album
            .folder
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned(),
    }
}

/// What a search compares with the albums found.
fn local(album: AlbumPage) -> Local {
    let durations = album.discs.iter().flat_map(|disc| &disc.tracks);
    Local {
        title: album.title,
        artist: album.artist,
        durations: durations
            .map(|track| u32::try_from((track.duration_ms + 500) / 1000).unwrap_or(0))
            .collect(),
    }
}

/// The answer to a failed call to Deezer: 502 `deezer_unreachable` when Deezer does not answer as
/// it should, 409 `deezer_disabled` when the setting "Deezer on" is off.
pub(crate) fn deezer_error(e: Error) -> ApiError {
    match e {
        Error::Disabled => ApiError::new(StatusCode::CONFLICT, "deezer_disabled", e.to_string()),
        Error::Client(_) | Error::Storage(_) => ApiError::internal(e),
        e => {
            tracing::warn!(error = %e, "Deezer did not answer");
            ApiError::new(StatusCode::BAD_GATEWAY, "deezer_unreachable", e.to_string())
        }
    }
}

/// Check before any provider I/O. Import and restore check again under the album lock.
fn ensure_editable(album: &portable::State) -> Result<(), ApiError> {
    if let Some(kind) = album.metadata_conflict() {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "metadata_conflict",
            "Resolve the existing album conflict first.".to_owned(),
        )
        .with_details(serde_json::json!({"kind": kind})));
    }
    Ok(())
}

/// Keep the album decision and the files used for matching in one read snapshot.
/// Release it before contacting the provider.
struct Comparison {
    previous: Option<portable::State>,
    files: Vec<albums::AlbumFile>,
    revision: String,
}

async fn comparison(state: &AppState, id: i64, edition: u64) -> Result<Comparison, ApiError> {
    let mut tx = state.db.read().begin().await.map_err(ApiError::internal)?;
    let previous = portable::load(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;
    if let Some(album) = &previous {
        ensure_editable(album)?;
    }
    let files = albums::files(&mut tx, id).await?;
    tx.commit().await.map_err(ApiError::internal)?;
    let revision = revision(id, edition, &files)?;
    Ok(Comparison {
        previous,
        files,
        revision,
    })
}

/// Includes the fingerprint as a rescan may retain the id of a replaced recording.
fn revision(id: i64, edition: u64, files: &[albums::AlbumFile]) -> Result<String, ApiError> {
    let bytes = serde_json::to_vec(&(id, edition, files)).map_err(ApiError::internal)?;
    Ok(covers::hash(&bytes))
}

fn comparison_changed() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "comparison_changed",
        "Compare the current recordings again.",
    )
}
