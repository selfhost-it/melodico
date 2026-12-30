//! The REST API of the music library: the lists and pages of the web app, and what each
//! user does with the music. The queries live in `melodico_core::library`. See docs/library-api.md.
//! The scan has its own routes (`scan`).

pub(crate) mod albums;
pub(crate) mod artists;
pub(crate) mod deezer;
pub(crate) mod download;
pub(crate) mod folders;
pub(crate) mod lyrics;
pub(crate) mod now_playing;
pub(crate) mod plays;
pub(crate) mod scan;
pub(crate) mod stream;
pub(crate) mod tracks;
pub(crate) mod transcode;
pub(crate) mod user_data;
pub(crate) mod visit;
pub(crate) mod waveform;

use axum::http::StatusCode;
use melodico_core::library::Error;

use crate::error::ApiError;

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        match e {
            Error::Invalid(message) => {
                ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", message)
            }
            Error::NotFound => ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such item"),
            Error::Internal(cause) => ApiError::internal(cause),
        }
    }
}
