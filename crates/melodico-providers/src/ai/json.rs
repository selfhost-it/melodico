//! The JSON answer of a text model, validated with serde.

#[cfg(test)]
mod tests;

use serde::de::DeserializeOwned;

use super::{AiError, TextModel, TextRequest};

/// The answer of `model` to `request`, parsed as `T`. An answer that is not valid JSON for `T` is
/// asked for once more; a second one fails with [`AiError::InvalidOutput`]. Provider errors are not
/// retried.
pub async fn complete_json<T: DeserializeOwned>(
    model: &dyn TextModel,
    request: &TextRequest,
) -> Result<T, AiError> {
    for _ in 0..2 {
        let text = model.complete(request).await?;
        if let Ok(value) = serde_json::from_str(&text) {
            return Ok(value);
        }
    }
    Err(AiError::InvalidOutput)
}
