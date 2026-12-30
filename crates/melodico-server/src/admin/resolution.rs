//! An administrator sees only differing fields. A decision is bound to the exact
//! comparison, including the bytes on disk and the storage destination.
pub(crate) mod books;
use crate::{AppState, auth::RequireAdmin, error::ApiError};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::Response,
};
use melodico_core::{
    events::Audience,
    settings::storage::{Category, Destination},
};
use melodico_scanner::{
    covers,
    portable::State as Album,
    sync::{self, recovery},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize, utoipa::ToSchema)]
#[schema(as=AlbumDifference)]
struct Difference {
    pointer: String,
    database: Value,
    file: Value,
}

#[derive(Serialize, utoipa::ToSchema)]
#[schema(as=AlbumComparison)]
pub(crate) struct Comparison {
    revision: String,
    destination: Destination,
    issue: Option<String>,
    failure: Option<melodico_core::config::media::Reason>,
    differences: Vec<Difference>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=AlbumChoice)]
enum Choice {
    Database,
    File,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as=AlbumDecision)]
enum Action {
    Fields,
    Database,
    File,
    Recreate,
    KeepDatabase,
    RestoreTags,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as=AlbumResolution)]
pub(crate) struct Request {
    revision: String,
    action: Action,
    #[serde(default)]
    fields: BTreeMap<String, Choice>,
}

fn conflict() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "comparison_changed",
        "Refresh the comparison before applying a decision",
    )
}

fn file_value(album: &Album, pointer: &str) -> Value {
    album.alternatives.get(pointer).cloned().unwrap_or_default()
}

async fn snapshot(state: &AppState, id: i64) -> Result<(Album, Comparison), ApiError> {
    let root = state.music_dir.as_deref().ok_or_else(conflict)?;
    let album = recovery::refresh(&state.db, root, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found", "No album document"))?;
    let destination = Category::MusicMetadata
        .read(
            state
                .db
                .read()
                .acquire()
                .await
                .map_err(ApiError::internal)?
                .as_mut(),
        )
        .await
        .map_err(ApiError::internal)?;
    let revision =
        covers::hash(&serde_json::to_vec(&(id, destination, &album)).map_err(ApiError::internal)?);
    let differences = album
        .conflicts
        .iter()
        .map(|p| {
            let incoming = file_value(&album, p);
            Difference {
                pointer: p.clone(),
                database: album.visible.pointer(p).unwrap_or(&Value::Null)["value"].clone(),
                file: incoming["value"].clone(),
            }
        })
        .collect();
    let issue = album.issue.clone();
    let failure = album.failure;
    Ok((
        album,
        Comparison {
            revision,
            destination,
            issue,
            failure,
            differences,
        },
    ))
}

#[utoipa::path(get,path="/api/admin/library/albums/{id}/comparison",operation_id="admin_album_compare",tag="admin",params(("id"=i64,Path)),
responses((status=200,description="Review the current differences",body=Comparison)))]
pub(crate) async fn compare(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let _guard = sync::lock(id).await;
    Ok(super::health::report(snapshot(&state, id).await?.1))
}

fn choose(album: &mut Album, request: &Request) -> Result<(), ApiError> {
    if album.issue.as_deref() == Some("missing") {
        match request.action {
            Action::KeepDatabase => album.keep_database = true,
            Action::Recreate => album.keep_database = false,
            Action::RestoreTags => {
                album.visible = album.tags.clone();
                album.local = json!({"album":{},"tracks":vec![json!({});album.ids.len()]});
                album.fallback = album.local.clone();
                album.file = Value::Null;
                album.bindings = vec![None; album.ids.len()];
                album.keep_database = false;
            }
            _ => return Err(conflict()),
        }
        return Ok(());
    }
    if album.issue.as_deref() == Some("changed") && matches!(request.action, Action::Database) {
        return Ok(());
    }
    if album.issue.is_some() || album.conflicts.is_empty() {
        return Err(conflict());
    }
    if matches!(request.action, Action::Fields) && request.fields.len() != album.conflicts.len() {
        return Err(conflict());
    }
    for path in &album.conflicts {
        let choice = match request.action {
            Action::Fields => request.fields.get(path).ok_or_else(conflict)?,
            Action::File => &Choice::File,
            Action::Database => &Choice::Database,
            _ => return Err(conflict()),
        };
        let (parent, key) = path.rsplit_once('/').ok_or_else(conflict)?;
        let value = file_value(album, path);
        let local = album.local.pointer_mut(parent).ok_or_else(conflict)?;
        match choice {
            Choice::Database => {
                let shown = album.visible.pointer_mut(parent).ok_or_else(conflict)?;
                // A frozen tag value may now differ from the recording. The
                // administrator explicitly chose it over the new source.
                if shown[key]["source"] == "tags" && album.tags.pointer(path) != Some(&shown[key]) {
                    shown[key]["source"] = json!("manual");
                    shown["updatedAt"] = json!(jiff::Timestamp::now().to_string());
                }
                local[key] = shown[key].clone();
            }
            Choice::File => {
                let shown = album.visible.pointer_mut(parent).ok_or_else(conflict)?;
                if value.is_null() {
                    shown.as_object_mut().ok_or_else(conflict)?.remove(key);
                } else {
                    shown[key] = value;
                }
                local.as_object_mut().ok_or_else(conflict)?.remove(key);
            }
        }
    }
    Ok(())
}

#[utoipa::path(post,path="/api/admin/library/albums/{id}/comparison",operation_id="admin_album_resolve",tag="admin",params(("id"=i64,Path)),
request_body=Request,responses((status=204,description="Decision saved"),(status=409,description="Refresh comparison or retry")))]
pub(crate) async fn apply(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<Request>,
) -> Result<StatusCode, ApiError> {
    let _guard = sync::lock(id).await;
    // A catalog-only choice must also keep the destination it was reviewed for.
    let _settings = state.db.transfer_gate.lock().await;
    let (mut album, comparison) = snapshot(&state, id).await?;
    if comparison.revision != request.revision {
        return Err(conflict());
    }
    choose(&mut album, &request)?;
    let destination = match request.action {
        Action::KeepDatabase | Action::RestoreTags => Destination::Data,
        Action::Recreate if comparison.destination != Destination::Album => return Err(conflict()),
        _ => comparison.destination,
    };
    let root = state.music_dir.as_deref().ok_or_else(conflict)?;
    if !recovery::apply(&state.db, root, id, album, destination)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(conflict());
    }
    state
        .events
        .publish("library.changed", Audience::All, &json!({"albums":[id]}));
    Ok(StatusCode::NO_CONTENT)
}
