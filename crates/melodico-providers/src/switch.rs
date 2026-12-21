use melodico_core::db::Db;
pub(crate) async fn on(db: &Db, key: &str) -> bool {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(None) => true,
        Ok(Some(value)) => serde_json::from_str(&value).unwrap_or_else(|_| {
            tracing::warn!(key, "invalid setting: provider counts as off");
            false
        }),
        Err(e) => {
            tracing::error!(key, error = %e, "cannot read the setting: provider counts as off");
            false
        }
    }
}
