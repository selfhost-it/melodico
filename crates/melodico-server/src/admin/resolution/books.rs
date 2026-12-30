//! Use the same comparison and removal choices for audiobook folders.
use super::{Action, Choice, Comparison, Difference, Request, conflict};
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
    book_sync::{self, State as Book},
    covers,
};
use serde_json::{Value, json};

async fn snapshot(state: &AppState, id: i64) -> Result<(Book, Comparison), ApiError> {
    let root = state.audiobooks_dir.as_deref().ok_or_else(conflict)?;
    let book = book_sync::comparison(&state.db, root, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| {
            ApiError::new(StatusCode::NOT_FOUND, "not_found", "No audiobook document")
        })?;
    let destination = Category::AudiobookMetadata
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
        covers::hash(&serde_json::to_vec(&(id, destination, &book)).map_err(ApiError::internal)?);
    let differences = book
        .conflicts
        .iter()
        .map(|(key, value)| Difference {
            pointer: format!("/audiobook/{key}"),
            database: book.visible["audiobook"][key]["value"].clone(),
            file: value["value"].clone(),
        })
        .collect();
    let issue = book.issue.clone();
    let failure = book.failure;
    Ok((
        book,
        Comparison {
            revision,
            destination,
            issue,
            failure,
            differences,
        },
    ))
}

#[utoipa::path(get,path="/api/admin/library/audiobooks/{id}/comparison",operation_id="admin_audiobook_compare",tag="admin",params(("id"=i64,Path)),
responses((status=200,description="Review audiobook differences",body=Comparison)))]
pub(crate) async fn compare(
    _: RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let _guard = book_sync::GATE.lock().await;
    let _settings = state.db.transfer_gate.lock().await;
    Ok(super::super::health::report(snapshot(&state, id).await?.1))
}

fn choose(book: &mut Book, request: &Request) -> Result<(), ApiError> {
    if book.issue.as_deref() == Some("missing") {
        match request.action {
            Action::KeepDatabase | Action::Recreate => {}
            Action::RestoreTags => {
                book.visible["audiobook"] = book.tags["audiobook"].clone();
                book.visible["audiobook"]["updatedAt"] = json!(jiff::Timestamp::now().to_string());
                book.visible["files"] = book.tags["files"].clone();
                book.file = Value::Null;
                book.local.clear();
                book.fallback = json!({});
            }
            _ => return Err(conflict()),
        }
        return Ok(());
    }
    if book.issue.as_deref() == Some("changed") && matches!(request.action, Action::Database) {
        return Ok(());
    }
    if book.issue.is_some()
        || book.conflicts.is_empty()
        || (matches!(request.action, Action::Fields)
            && request.fields.len() != book.conflicts.len())
    {
        return Err(conflict());
    }
    let shown = &mut book.visible["audiobook"];
    for (key, value) in &book.conflicts {
        let choice = match request.action {
            Action::Fields => request
                .fields
                .get(&format!("/audiobook/{key}"))
                .ok_or_else(conflict)?,
            Action::Database => &Choice::Database,
            Action::File => &Choice::File,
            _ => return Err(conflict()),
        };
        match choice {
            Choice::Database => {
                if shown[key]["source"] == "tags" && book.tags["audiobook"][key] != shown[key] {
                    shown[key]["source"] = json!("manual");
                }
                book.local.insert(key.clone(), shown[key].clone());
            }
            Choice::File => {
                if value.is_null() {
                    shown.as_object_mut().ok_or_else(conflict)?.remove(key);
                } else {
                    shown[key] = value.clone();
                }
                book.local.remove(key);
            }
        }
    }
    shown["updatedAt"] = json!(jiff::Timestamp::now().to_string());
    Ok(())
}

#[utoipa::path(post,path="/api/admin/library/audiobooks/{id}/comparison",operation_id="admin_audiobook_resolve",tag="admin",params(("id"=i64,Path)),
request_body=Request,responses((status=204,description="Decision saved"),(status=409,description="Refresh comparison or retry")))]
pub(crate) async fn apply(
    RequireAdmin(admin): RequireAdmin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(request): Json<Request>,
) -> Result<StatusCode, ApiError> {
    let _guard = book_sync::GATE.lock().await;
    let _settings = state.db.transfer_gate.lock().await;
    let (mut book, comparison) = snapshot(&state, id).await?;
    if comparison.revision != request.revision {
        return Err(conflict());
    }
    choose(&mut book, &request)?;
    let destination = match request.action {
        Action::KeepDatabase | Action::RestoreTags => Destination::Data,
        Action::Recreate if comparison.destination != Destination::Album => return Err(conflict()),
        _ => comparison.destination,
    };
    let root = state.audiobooks_dir.as_deref().ok_or_else(conflict)?;
    if !book_sync::resolve(
        &state.db,
        root,
        id,
        admin.user_id,
        book,
        destination,
        matches!(request.action, Action::RestoreTags),
    )
    .await
    .map_err(ApiError::internal)?
    {
        return Err(conflict());
    }
    state.events.publish(
        "library.changed",
        Audience::All,
        &json!({"audiobooks":[id]}),
    );
    Ok(StatusCode::NO_CONTENT)
}
