//! The JSON answer of a text model, validated with serde.

#[cfg(test)]
mod tests;

use melodico_core::metrics::providers::{Call, Operation, Outcome};
use serde::de::DeserializeOwned;

use super::{AiError, TextModel, TextRequest};

/// The answer of `model` to `request`, parsed as `T`. An answer that is not valid JSON for `T` is
/// asked for once more; a second one fails with [`AiError::InvalidOutput`]. Provider errors are not
/// retried.
pub async fn complete_json<T: DeserializeOwned>(
    model: &dyn TextModel,
    request: &TextRequest,
) -> Result<T, AiError> {
    let mut call = Call::new(Operation::Text(model.provider()));
    for _ in 0..2 {
        let text = model.attempt(request, &mut call).await?;
        if let Ok(value) = serde_json::from_str(&text) {
            call.end(Outcome::Ok);
            return Ok(value);
        }
        call.end(Outcome::Invalid);
    }
    Err(AiError::InvalidOutput)
}
