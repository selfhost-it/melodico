use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use melodico_core::audiobooks::ratings;
use serde::Deserialize;
use serde_json::json;

use crate::{AppState, auth::CurrentUser, error::ApiError, library::user_data::changed};

#[derive(Deserialize, utoipa::ToSchema)]
pub(crate) struct AudiobookRating {
    /// One to five stars, or null to remove the rating.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, minimum = 1, maximum = 5)]
    rating: Option<i64>,
}

#[utoipa::path(
    put, path = "/api/audiobooks/{id}/rating", operation_id = "audiobooks_rate",
    tag = "audiobooks", params(("id" = i64, Path)), request_body = AudiobookRating,
    responses((status = 204, description = "Rating updated"))
)]
pub(crate) async fn set(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<i64>,
    Json(body): Json<AudiobookRating>,
) -> Result<StatusCode, ApiError> {
    ratings::set(&state.db, user.user_id, id, body.rating).await?;
    changed(
        &state,
        &user,
        &json!({"kind":"audiobook","id":id,"rating":body.rating}),
    );
    Ok(StatusCode::NO_CONTENT)
}
