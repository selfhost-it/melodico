use super::{Db, Item, Outcome, Part, Path, Reason, inspect, io, record, sync, verify};

pub(super) async fn belongs(db: &Db, item: Item) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM albums WHERE id=? AND album_artist_id=? AND track_count>0)",
    )
    .bind(item.album)
    .bind(item.id)
    .fetch_one(db.read())
    .await
}

pub(super) async fn shared_copy(
    db: &Db,
    root: &Path,
    data: &Path,
    item: Item,
    queued: bool,
) -> sqlx::Result<Outcome> {
    use crate::artists::shared::ResultFile;
    // Never create a directory on an unmounted library. The representative
    // album must still be a live credit of this particular identity.
    let recordings = inspect::recordings(db, item).await?;
    let base = root.to_owned();
    if let Err(error) = tokio::task::spawn_blocking(move || verify(&base, recordings))
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?
    {
        return record(
            db,
            item,
            Outcome::Failed(sync::reason(&error)),
            "",
            error.kind() == io::ErrorKind::AlreadyExists,
        )
        .await;
    }
    let result = inspect::shared(db, root, data, item, false).await?;
    if item.part == Part::ArtistProfile
        && let ResultFile::Failed(reason) = result
    {
        return record(db, item, Outcome::Failed(reason), "", false).await;
    }
    if queued && item.part == Part::ArtistProfile && matches!(result, ResultFile::Conflict) {
        // A different file appeared while the destination was unavailable.
        // Leave the transfer blocked until a read-only comparison succeeds.
        let revision = crate::artists::shared::revision(db, root, item.id).await?;
        return record(db, item, Outcome::Failed(Reason::Io), &revision, true).await;
    }
    if queued {
        record(db, item, Outcome::Kept, "", false).await?;
    }
    Ok(match result {
        ResultFile::Written => Outcome::Written,
        ResultFile::Failed(reason) => Outcome::Failed(reason),
        _ => Outcome::Kept,
    })
}
