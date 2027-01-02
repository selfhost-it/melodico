//! Walk only the private indices. Opening the account menu cannot trigger a
//! media write, a scan or a provider request.
use super::{Access, Current, SyncIssue, music};
use crate::covers;
use melodico_core::{
    config::media::{MediaRoot, Reason},
    db::Db,
    settings::storage::{self, Destination},
};
use serde::Serialize;
use sqlx::{Connection, SqliteConnection, types::Json};
use std::collections::BTreeMap;

impl SyncIssue {
    pub(super) fn new(
        library: MediaRoot,
        work_id: Option<i64>,
        category: &str,
        kind: &str,
    ) -> Self {
        Self {
            id: 0,
            library,
            work_id,
            category: category.into(),
            kind: kind.into(),
            title: String::new(),
            creator: String::new(),
            folder: String::new(),
            detail: None,
            reason: None,
            detected_at: 0,
            ignored_at: None,
            resolved_at: None,
            tracks: None,
            pending: 0,
            before: None,
            after: None,
        }
    }

    pub(super) fn record(self, items: &mut Current, slot: String, version: impl Serialize) {
        let data = serde_json::json!([self.kind, self.reason, self.detail, version]);
        items.insert(slot, (covers::hash(data.to_string().as_bytes()), self));
    }

    pub(super) fn waiting(&mut self, reason: Option<Reason>) {
        self.pending = 1;
        self.reason = reason;
        if reason.is_some() {
            self.kind = "access".into();
        }
    }
}

async fn collect(conn: &mut SqliteConnection, access: Access) -> sqlx::Result<Current> {
    let settings = storage::load(conn).await?;
    let mut items = Current::new();
    let enabled = match access.root {
        MediaRoot::Music => {
            music::collect(conn, &mut items).await?;
            let s = settings.music;
            [
                s.metadata,
                s.covers,
                s.lyrics,
                s.artist_metadata,
                s.artist_photos,
            ]
            .contains(&Destination::Album)
        }
        MediaRoot::Audiobooks => {
            super::books::collect(conn, &mut items).await?;
            let s = settings.audiobooks;
            [s.metadata, s.covers].contains(&Destination::Album)
        }
    };
    let full = items
        .values()
        .any(|(_, i)| i.reason == Some(Reason::OutOfSpace));
    let reason = if full {
        Some(Reason::OutOfSpace)
    } else {
        access.reason
    };
    if let Some(reason) = reason.filter(|_| enabled) {
        let mut root = SyncIssue::new(access.root, None, "mixed", "root");
        root.reason = Some(reason);
        items.retain(|_, (_, i)| {
            if matches!(i.kind.as_str(), "access" | "pending" | "unreadable")
                || (i.pending > 0 && matches!(i.kind.as_str(), "shared_profile" | "shared_photo"))
            {
                root.pending += i.pending;
                false
            } else {
                true
            }
        });
        root.record(&mut items, "root".into(), ());
    }
    Ok(items)
}

async fn apply(conn: &mut SqliteConnection, name: &str, mut fresh: Current) -> sqlx::Result<()> {
    super::expire_resolved(conn, name).await?;
    let old = sqlx::query_as::<_, (i64, String, String, String)>(
        "SELECT id,slot,revision,summary FROM sync_issues WHERE library=? AND resolved_at IS NULL",
    )
    .bind(name)
    .fetch_all(&mut *conn)
    .await?;
    for (id, slot, revision, prior) in old {
        if let Some((latest, item)) = fresh.get(&slot)
            && *latest == revision
        {
            if serde_json::to_string(item).map_err(|e| sqlx::Error::Encode(Box::new(e)))? != prior {
                sqlx::query("UPDATE sync_issues SET summary=? WHERE id=?")
                    .bind(Json(item))
                    .bind(id)
                    .execute(&mut *conn)
                    .await?;
            }
            fresh.remove(&slot);
        } else {
            sqlx::query("UPDATE sync_issues SET resolved_at=unixepoch() WHERE id=?")
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
    }
    for (slot, (revision, item)) in fresh {
        sqlx::query("INSERT INTO sync_issues(library,slot,revision,summary) VALUES(?,?,?,?)")
            .bind(name)
            .bind(slot)
            .bind(revision)
            .bind(Json(item))
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn version(conn: &mut SqliteConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(conn)
        .await
}

pub(super) async fn refresh(db: &Db, allowed: &[Access]) -> sqlx::Result<()> {
    // Keep the writer free during a large catalog read. Check data_version on
    // the same connection after reserving the writer, to avoid losing repairs.
    for _ in 0..2 {
        let mut conn = db.read().acquire().await?;
        let before = version(&mut conn).await?;
        let mut tx = conn.begin().await?;
        let mut next = BTreeMap::new();
        for &access in allowed {
            next.insert(access.name(), collect(&mut tx, access).await?);
        }
        tx.commit().await?;
        let mut writer = db.begin_write().await?;
        if version(&mut conn).await? != before {
            continue;
        }
        for (name, items) in next {
            apply(&mut writer, name, items).await?;
        }
        return writer.commit().await;
    }
    // A busy catalog must still make progress.
    let mut writer = db.begin_write().await?;
    for &access in allowed {
        let items = collect(&mut writer, access).await?;
        apply(&mut writer, access.name(), items).await?;
    }
    writer.commit().await
}
