//! `GET /api/search`: the palette's search of the library. See docs/search.md.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use melodico_core::access::Library;
use melodico_core::search::{self, Found, Kind};
use serde::Deserialize;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// Items per kind when the request gives no `limit`, and the most it may ask.
const LIMIT: i64 = 10;
const MAX_LIMIT: i64 = 50;

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Params {
    /// The text to find; empty, nothing is found.
    #[serde(default)]
    q: String,
    /// Kinds separated by commas: `album`, `artist`, `track`, `playlist`; every kind if missing.
    types: Option<String>,
    /// Items per kind, 1 to 50; 10 if missing.
    limit: Option<i64>,
}

/// `GET /api/search?q=&types=album,artist,track,playlist&limit=`: the items whose name holds `q`,
/// one list per kind, the best first. A user without the music library finds nothing.
#[utoipa::path(
    get,
    path = "/api/search",
    operation_id = "search",
    tag = "library",
    params(Params),
    responses((status = 200, description = "OK", body = Found))
)]
pub(crate) async fn search(
    user: CurrentUser,
    State(state): State<AppState>,
    Query(params): Query<Params>,
) -> Result<Json<Found>, ApiError> {
    let kinds = kinds(params.types.as_deref())?;
    let limit = params.limit.unwrap_or(LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit goes from 1 to {MAX_LIMIT}")));
    }
    if !user.access.libraries.contains(Library::Music) {
        return Ok(Json(Found::default()));
    }
    let found = search::find(&state.db, user.user_id, &params.q, &kinds, limit).await;
    Ok(Json(found.map_err(ApiError::internal)?))
}

/// The kinds of `types`, each once; every kind for `None`.
fn kinds(types: Option<&str>) -> Result<Vec<Kind>, ApiError> {
    let Some(types) = types else {
        return Ok(Kind::ALL.to_vec());
    };
    let mut kinds = Vec::new();
    for name in types.split(',').map(str::trim) {
        let kind = Kind::ALL
            .into_iter()
            .find(|k| k.as_str() == name)
            .ok_or_else(|| invalid(format!("unknown type '{name}'")))?;
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    Ok(kinds)
}

fn invalid(message: String) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
}
