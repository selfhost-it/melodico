//! The radio for the listeners: the logos of the stations, their streams, the
//! personal stations, the favorites and the history, the catalog of the radio page.

pub(crate) mod browse;
pub(crate) mod custom;
pub(crate) mod favorites;
pub(crate) mod stream;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use melodico_media::logo::Logo;

use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;

/// `GET /api/radio/stations/{id}/logo`: the logo of a station as a PNG of at most 128 pixels, or
/// an SVG with its initials. The server downloads the logo, so the browser never contacts the
/// station.
#[utoipa::path(
    get,
    path = "/api/radio/stations/{id}/logo",
    operation_id = "radio_logo",
    tag = "radio",
    params(("id" = String, Path)),
    responses((status = 200, description = "The logo, PNG or SVG", content_type = "image/png"))
)]
pub(crate) async fn logo(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let station = melodico_core::radio::logo(&state.db, user.user_id, &id)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "cannot read a station");
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Internal Server Error",
            )
        })?;
    let Some((name, url)) = station else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such station",
        ));
    };
    Ok(match state.logos.get(&url, &name).await {
        Logo::Png(png) => (
            [
                (CONTENT_TYPE, "image/png"),
                (CACHE_CONTROL, "private, max-age=86400"),
            ],
            png,
        )
            .into_response(),
        // Shorter: the logo may come once the station's site answers again.
        Logo::Placeholder(svg) => (
            [
                (CONTENT_TYPE, "image/svg+xml"),
                (CACHE_CONTROL, "private, max-age=3600"),
            ],
            svg,
        )
            .into_response(),
    })
}
