//! Observe only final audio data. These streaming responses have no trailers.
//! No buffering, polling ahead or change in backpressure.
use axum::body::Body;
use axum::http::header::CONTENT_LENGTH;
use axum::response::Response;
use futures_util::{StreamExt, stream};
use melodico_core::metrics::delivery::{Api, Playback, Transfer};
use melodico_core::metrics::metrics;
use tokio_util::sync::CancellationToken;

pub(crate) fn playback(
    response: Response,
    source: Playback,
    api: Api,
    stopping: &CancellationToken,
) -> Response {
    let transfer = metrics().playback(source, api, length(&response), stopping.clone());
    observe(response, transfer)
}

pub(crate) fn length(response: &Response) -> Option<u64> {
    response
        .headers()
        .get(CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

pub(crate) fn observe(response: Response, mut transfer: Transfer) -> Response {
    response.map(|body| {
        let mut chunks = body.into_data_stream();
        Body::from_stream(stream::poll_fn(move |cx| {
            let item = std::task::ready!(chunks.poll_next_unpin(cx));
            match &item {
                Some(Ok(bytes)) => transfer.chunk(bytes.len()),
                Some(Err(_)) => transfer.end(true),
                None => transfer.end(false),
            }
            std::task::Poll::Ready(item)
        }))
    })
}

/// Only successful file bodies enter playback accounting. A 304 or 416
/// contributes to the range decision even though there is no playback.
pub(crate) fn file(
    response: Response,
    source: Playback,
    play: &crate::library::stream::Play,
    headers: &axum::http::HeaderMap,
    stopping: &CancellationToken,
) -> Response {
    use axum::http::{StatusCode, header::RANGE};
    use melodico_core::metrics::ranges::Selection;
    if play.head {
        return response;
    }
    let (Playback::Original(file) | Playback::Transcode(file)) = source else {
        return response;
    };
    let selection = match response.status() {
        StatusCode::NOT_MODIFIED => Selection::NotModified,
        StatusCode::RANGE_NOT_SATISFIABLE => Selection::Unsatisfiable,
        StatusCode::PARTIAL_CONTENT => Selection::Partial,
        StatusCode::OK
            if matches!(source, Playback::Transcode(_)) && play.offset.is_some_and(|n| n > 0.0) =>
        {
            Selection::Offset
        }
        StatusCode::OK if headers.contains_key(RANGE) => Selection::Ignored,
        StatusCode::OK => Selection::Full,
        _ => return response,
    };
    metrics().audio_range(file, play.api, selection);
    if !matches!(
        response.status(),
        StatusCode::OK | StatusCode::PARTIAL_CONTENT
    ) {
        return response;
    }
    playback(response, source, play.api, stopping)
}

pub(crate) fn download(
    response: Response,
    source: melodico_core::metrics::downloads::Download,
    head: bool,
    stopping: &CancellationToken,
) -> Response {
    if head || !response.status().is_success() {
        return response;
    }
    let transfer = metrics().download(source, length(&response), stopping.clone());
    observe(response, transfer)
}
