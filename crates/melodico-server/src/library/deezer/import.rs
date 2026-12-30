//! Step 4 of the import: the values of the Deezer album chosen go to the album of the library
//! and to the tracks the user matched, in one transaction; "Restore from files" takes them
//! back. The music files are never touched. See docs/deezer.md, "Import".

use std::collections::HashSet;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use melodico_core::events::Audience;
use melodico_core::library::albums;
use melodico_providers::deezer::matching::{self, Method};
use melodico_providers::deezer::models::{Album, Track};
use melodico_scanner::covers::{self, Cover};
use melodico_scanner::credits::{credits, norm};
use melodico_scanner::imports::{self, Import};
use melodico_scanner::{artists, portable, sync};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::matching::file;
use super::preview::{Mode, Name, Outcome, fields, not_found};
use crate::AppState;
use crate::auth::CurrentUser;
use crate::error::ApiError;
use crate::session::now;

/// The request of an import.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = DeezerImportRequest)]
pub(crate) struct ImportRequest {
    /// The Deezer album chosen in step 1.
    deezer_album_id: u64,
    /// `replace` when absent.
    #[serde(default)]
    mode: Mode,
    /// "Usa la copertina di Deezer".
    use_cover: bool,
    /// The Deezer track of each file, as the user left the matches of step 3. A file left out, or
    /// without a track, keeps its values.
    mapping: Vec<Mapped>,
}

/// The Deezer track of a file.
#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerMapped)]
pub(crate) struct Mapped {
    /// The id of the track of the library.
    track_id: i64,
    /// Null: "Non importare il titolo".
    deezer_track_id: Option<u64>,
}

/// What the import did: "Importato".
#[derive(Debug, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerImported)]
pub(crate) struct Imported {
    deezer_album_id: u64,
    /// The title of the Deezer album.
    title: String,
    /// Whether the album took the cover of Deezer.
    cover: bool,
    /// The files that took the values of a Deezer track.
    tracks: usize,
}

/// `POST /api/albums/{id}/deezer/import`: imports the Deezer album into the album `id`, the fields
/// as step 2 shows them in the mode chosen, the cover if chosen, and each file the values of its
/// Deezer track. An earlier import of the album is replaced. Sends `library.changed`.
#[utoipa::path(
    post,
    path = "/api/albums/{id}/deezer/import",
    operation_id = "deezer_import",
    tag = "library",
    params(("id" = i64, Path)),
    request_body = ImportRequest,
    responses((status = 200, description = "OK", body = Imported))
)]
pub(crate) async fn import(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<ImportRequest>,
) -> Result<Json<Imported>, ApiError> {
    let mut album = albums::album(&state.db, user.user_id, id).await?;
    super::preview::before_import(&state.db, &mut album).await?;
    let files = albums::files(&state.db, id).await?;
    let (deezer, tracks) = state
        .deezer
        .album(request.deezer_album_id)
        .await
        .map_err(not_found)?;
    check(&request.mapping, &files, &tracks)?;
    let local: Vec<_> = files.iter().map(file).collect();
    let auto = matching::matches(&local, &tracks);
    let mut matched = Vec::new();
    for entry in &request.mapping {
        let Some(deezer_id) = entry.deezer_track_id else {
            continue;
        };
        let at = files.iter().position(|f| f.id == entry.track_id);
        let found = at.and_then(|at| auto[at].track.map(|t| (tracks[t].id, auto[at].method)));
        let method = match found {
            Some((auto_id, method)) if auto_id == deezer_id => method_name(method),
            _ => "manual".to_owned(),
        };
        if let Some(track) = tracks.iter().find(|t| t.id == deezer_id) {
            matched.push(track_of(entry.track_id, track, method));
        }
    }
    let rows = fields(&album, &deezer, tracks.len(), request.mode);
    let changed = |name: Name| {
        rows.iter().any(|row| {
            row.field == name && matches!(row.outcome, Outcome::Replaced | Outcome::Added)
        })
    };
    let kept = |name: Name| {
        rows.iter()
            .any(|row| row.field == name && row.outcome == Outcome::Kept)
    };
    let (artist, picture) = if kept(Name::Artist) {
        (None, None)
    } else {
        let (artist, picture) = artist(&state, &deezer).await;
        (Some(artist), picture)
    };
    let cover = if request.use_cover {
        cover(&state, &deezer).await
    } else {
        None
    };
    let date = deezer
        .release_date
        .clone()
        .filter(|d| !d.starts_with("0000"));
    let import = Import {
        album_id: id,
        deezer_album_id: i64::try_from(deezer.id).unwrap_or(i64::MAX),
        title: changed(Name::Title).then(|| deezer.title.trim().to_owned()),
        artist,
        release_date: date.filter(|_| changed(Name::ReleaseDate)),
        label: deezer.label.clone().filter(|_| changed(Name::Label)),
        genres: changed(Name::Genres)
            .then(|| deezer.genres.iter().map(|g| g.name.clone()).collect()),
        fill: request.mode == Mode::Fill,
        user_id: Some(user.user_id),
        imported_at: now(),
        mapping: json!(request.mapping).to_string(),
        cover,
        tracks: matched,
    };
    save(&state, &import, picture.as_deref()).await?;
    changed_event(&state, id);
    Ok(Json(Imported {
        deezer_album_id: deezer.id,
        title: deezer.title,
        cover: import.cover.is_some(),
        tracks: import.tracks.len(),
    }))
}

async fn save(state: &AppState, import: &Import, picture: Option<&str>) -> Result<(), ApiError> {
    let id = import.album_id;
    let _guard = sync::lock(id).await;
    let mut tx = state.db.begin_write().await.map_err(ApiError::internal)?;
    let before = portable::current(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;
    ensure_editable(&before)?;
    imports::apply(&mut tx, import)
        .await
        .map_err(ApiError::internal)?;
    let stamp = jiff::Timestamp::now().to_string();
    sync::imported(&mut tx, id, before, &stamp, Some(import))
        .await
        .map_err(ApiError::internal)?;
    let main = artists::main_artist(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;
    if let (Some(artist), Some(provider), Some(hash)) = (main, import.artist.as_ref(), picture) {
        artists::portraits::select(&mut tx, artist, provider.deezer_id, hash, &stamp, Some(id))
            .await
            .map_err(ApiError::internal)?;
    }
    tx.commit().await.map_err(ApiError::internal)?;
    flush(state, id).await?;
    if let Some(artist) = main {
        artists::background(
            &state.db,
            state.music_dir.as_deref(),
            Some(&state.data_dir),
            Some(artist),
        );
    }
    Ok(())
}

/// `POST /api/albums/{id}/deezer/restore`: "Ripristina dai file". The album `id` and its tracks
/// show the values of their files again, the cover of the files among them; the records of the
/// import go, the Deezer archive stays. Sends `library.changed`.
#[utoipa::path(
    post,
    path = "/api/albums/{id}/deezer/restore",
    operation_id = "deezer_restore",
    tag = "library",
    params(("id" = i64, Path)),
    responses((status = 204, description = "Restored"))
)]
pub(crate) async fn restore(
    user: CurrentUser,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    albums::album(&state.db, user.user_id, id).await?;
    let _guard = sync::lock(id).await;
    let mut tx = state.db.begin_write().await.map_err(ApiError::internal)?;
    let before = portable::current(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;
    ensure_editable(&before)?;
    imports::restore(&mut tx, id)
        .await
        .map_err(ApiError::internal)?;
    sync::imported(
        &mut tx,
        id,
        before,
        &jiff::Timestamp::now().to_string(),
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;
    flush(&state, id).await?;
    changed_event(&state, id);
    Ok(StatusCode::NO_CONTENT)
}

fn ensure_editable(before: &portable::State) -> Result<(), ApiError> {
    if !before.conflicts.is_empty()
        || matches!(
            before.issue.as_deref(),
            Some("changed" | "missing" | "edition" | "ambiguous")
        )
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "metadata_conflict",
            "Resolve the existing album conflict first.".to_owned(),
        ));
    }
    Ok(())
}

async fn flush(state: &AppState, id: i64) -> Result<(), ApiError> {
    if let Some(root) = &state.music_dir {
        covers::portable::flush(&state.db, root, id, &state.data_dir)
            .await
            .map_err(ApiError::internal)?;
        melodico_scanner::artists::portraits::flush(&state.db, root, id, &state.data_dir)
            .await
            .map_err(ApiError::internal)?;
        sync::flush(&state.db, root, id)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(())
}

fn changed_event(state: &AppState, album: i64) {
    state.events.publish(
        "library.changed",
        Audience::All,
        &json!({ "albums": [album] }),
    );
}

/// 422 unless each file of `mapping` is a present file of the album, each once, and each Deezer
/// track one of the Deezer album, each once.
fn check(
    mapping: &[Mapped],
    files: &[albums::AlbumFile],
    tracks: &[Track],
) -> Result<(), ApiError> {
    let invalid = |message: &str| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_request",
            message.to_owned(),
        )
    };
    let (mut seen, mut taken) = (HashSet::new(), HashSet::new());
    for entry in mapping {
        if !files.iter().any(|f| f.id == entry.track_id) || !seen.insert(entry.track_id) {
            return Err(invalid(
                "a file of the mapping is not a file of the album, or comes twice",
            ));
        }
        if let Some(deezer_id) = entry.deezer_track_id
            && (!tracks.iter().any(|t| t.id == deezer_id) || !taken.insert(deezer_id))
        {
            return Err(invalid(
                "a track of the mapping is not a track of the Deezer album, or comes twice",
            ));
        }
    }
    Ok(())
}

/// The name of a method, as the API and `track_matches` write it.
fn method_name(method: Method) -> String {
    serde_json::to_value(method)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// How sure a match is, from 0 to 1, by its method; the choice of the user is sure.
fn confidence(method: &str) -> f64 {
    match method {
        "same_title" | "manual" => 1.0,
        "file_name" => 0.9,
        "same_duration" => 0.8,
        "duration_twin" => 0.5,
        "duration_near" => 0.4,
        _ => 0.0,
    }
}

/// The values of the Deezer `track` for the track `id` of the library: its title without the
/// guests named in it, who join the guests (`contributors`) after the main artist.
fn track_of(id: i64, track: &Track, method: String) -> imports::Track {
    let mut names = vec![track.artist.name.clone()];
    for c in &track.contributors {
        if !names.iter().any(|n| norm(n) == norm(&c.name)) {
            names.push(c.name.clone());
        }
    }
    let found = credits(&names, &track.title);
    imports::Track {
        track_id: id,
        deezer_track_id: i64::try_from(track.id).unwrap_or(i64::MAX),
        title: found.title,
        disc: i64::from(track.disk_number.max(1)),
        number: i64::from(track.track_position),
        artists: found.main.into_iter().chain(found.guests).collect(),
        confidence: confidence(&method),
        method,
    }
}

/// The artist of the Deezer `album`, with its picture saved in the archive when Deezer has one. The
/// picture is an extra: a failure to read it is logged.
async fn artist(state: &AppState, album: &Album) -> (imports::Artist, Option<String>) {
    let picture = match state.deezer.artist(album.artist.id).await {
        Ok(artist) => state.deezer.picture(&artist).await,
        Err(e) => Err(e),
    };
    let hash = match picture {
        Ok(Some(path)) => crate::images::hash_file(path).await.ok(),
        Ok(None) => None,
        Err(e) => {
            tracing::warn!(error = %e, "Deezer import: the picture of the artist cannot be read");
            None
        }
    };
    (
        imports::Artist {
            name: album.artist.name.trim().to_owned(),
            deezer_id: i64::try_from(album.artist.id).unwrap_or(i64::MAX),
            picture: hash.is_some(),
        },
        hash,
    )
}

/// The cover of the Deezer `album` from the archive, with its hash and dominant color; none when
/// Deezer has none, or it cannot be read (logged).
async fn cover(state: &AppState, album: &Album) -> Option<Cover> {
    let file = match state.deezer.cover(album).await {
        Ok(file) => file?,
        Err(e) => {
            tracing::warn!(error = %e, "Deezer import: the cover cannot be read");
            return None;
        }
    };
    let reference = album.id.to_string();
    tokio::task::spawn_blocking(move || {
        let read = std::fs::read(file).map_err(|e| e.to_string());
        covers::found("deezer", &reference, read)
    })
    .await
    .ok()
    .flatten()
}
