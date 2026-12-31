use crate::metrics::body;
use axum::http::Method;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, header::CONTENT_DISPOSITION},
    response::Response,
};
use melodico_core::metrics::downloads::Download;
use melodico_core::{audiobooks, library::Error};
use melodico_media::{
    download::{self, Entry},
    transcode::Input,
};

use super::media;
use crate::{
    AppState,
    auth::CurrentUser,
    error::ApiError,
    library::{
        download::{Archive, attachment, zip_response},
        stream,
    },
};

/// Download the original file or a ZIP in playback order.
#[utoipa::path(
    get, path = "/api/audiobooks/{id}/download", operation_id = "audiobooks_download",
    tag = "audiobooks", params(("id" = i64, Path)),
    responses(
        (status = 200, content(("audio/*"), ("application/octet-stream"), ("application/zip"))),
        (status = 206, description = "Partial file"),
        (status = 304, description = "Not modified"),
        (status = 416, description = "Invalid range")
    )
)]
pub(crate) async fn book(
    State(state): State<AppState>,
    viewer: CurrentUser,
    Path(id): Path<i64>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let detail = audiobooks::detail(&state.db, viewer.user_id, id)
        .await
        .inspect_err(media::selection)?;
    if state.audiobooks_dir.is_none() || detail.files.is_empty() {
        media::selection(&Error::NotFound);
        return Err(Error::NotFound.into());
    }
    let book = detail.book;
    let folder = download::clean(&match book.authors.first() {
        Some(author) => format!("{author} - {}", book.title),
        None => book.title,
    });
    if let [file] = detail.files.as_slice() {
        let name = download::track_name(None, None, &folder, &file.name);
        let source = media::open_audio(&state, &file.path).await?;
        let mut response = stream::original(
            &state,
            Input::Open(source),
            media::format(&file.name).0,
            file.duration_ms,
            &headers,
        )
        .await?;
        response
            .headers_mut()
            .insert(CONTENT_DISPOSITION, attachment(&name));
        return Ok(body::download(
            response,
            Download::Book,
            method == Method::HEAD,
            &state.stopping,
        ));
    }
    let names = download::unique(
        detail
            .files
            .iter()
            .map(|f| download::clean(&f.name))
            .collect(),
    );
    let entries = detail
        .files
        .into_iter()
        .zip(names)
        .map(|(file, name)| Entry {
            name: format!("{folder}/{name}"),
            path: file.path.into(),
        })
        .collect();
    let source = state.clone();
    let response = zip_response(
        &state,
        Archive::Book(id),
        &folder,
        move |writer| async move {
            let source = &source;
            download::zip_with(entries, writer, |path| async move {
                // A missing chapter must fail the whole download.
                media::open_audio(source, path)
                    .await
                    .map(tokio::fs::File::from_std)
                    .map_err(|_| std::io::Error::other("cannot open audiobook file"))
            })
            .await
        },
    );
    Ok(body::download(
        response,
        Download::BookZip,
        method == Method::HEAD,
        &state.stopping,
    ))
}
