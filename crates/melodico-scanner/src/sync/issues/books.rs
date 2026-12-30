use super::{Current, SyncIssue};
use crate::book_sync::State;
use melodico_core::config::media::MediaRoot::Audiobooks;
use sqlx::{SqliteConnection, types::Json};
use std::path::{Component, Path};

pub(super) async fn collect(conn: &mut SqliteConnection, items: &mut Current) -> sqlx::Result<()> {
    let rows = sqlx::query_as::<_,(i64,String,String,String,Json<State>)>(
        "SELECT id,title,coalesce(json_extract(authors,'$[0]'),''),folder_path,state
         FROM book_documents INDEXED BY sync_books JOIN audiobooks ON id=book_id
         WHERE missing_since IS NULL AND (json_extract(state,'$.issue') IS NOT NULL OR json_extract(state,'$.conflicts') <> '{}'
         OR json_extract(state,'$.pending') OR json_extract(state,'$.cover.pending')
         OR json_extract(state,'$.cover.conflict') OR json_extract(state,'$.failure') IS NOT NULL)")
        .fetch_all(conn).await?;
    for (id, title, creator, folder, Json(s)) in rows {
        let new = |category: &str, kind: &str| {
            let mut item = SyncIssue::new(Audiobooks, Some(id), category, kind);
            item.title.clone_from(&title);
            item.creator.clone_from(&creator);
            if Path::new(&folder)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
            {
                item.folder.clone_from(&folder);
            }
            item
        };
        if let Some(kind) = s.issue.as_deref() {
            let mut row = new("metadata", kind);
            row.pending = usize::from(s.pending);
            row.detail = s.detail.as_deref().map(|d| {
                d.strip_prefix("unsupported schema version ")
                    .unwrap_or(d)
                    .to_owned()
            });
            row.record(items, format!("document:{id}"), &s.observed);
        } else if let Some((key, _)) = s.conflicts.first_key_value() {
            let mut row = new("metadata", "conflict");
            row.detail = Some(format!("/audiobook/{key}"));
            row.pending = usize::from(s.pending);
            let kept: Vec<_> = s
                .conflicts
                .keys()
                .map(|k| &s.visible["audiobook"][k])
                .collect();
            row.record(items, format!("conflict:{id}"), (&s.conflicts, kept));
        } else if s.pending || s.failure.is_some() {
            let mut row = new("metadata", "pending");
            row.waiting(s.failure);
            row.record(items, format!("metadata:{id}"), &s.local);
        }
        if s.cover.conflict || s.cover.pending {
            let mut row = new("covers", "pending");
            if s.cover.conflict {
                row.kind = "cover_changed".into();
            } else {
                row.waiting(s.cover.failure);
            }
            row.record(items, format!("cover:{id}"), s.cover);
        }
    }
    Ok(())
}
