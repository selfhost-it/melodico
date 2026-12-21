//! The setting "Open Library on": `openlibrary.enabled` in the `settings` table, `true` or `false`. It is on
//! by default. While it is off, melodico calls no Open Library API and the UI shows no Open Library action.

use melodico_core::db::Db;

/// The key of the setting.
pub const ENABLED_KEY: &str = "openlibrary.enabled";

/// Whether Open Library is on. A missing value is the default, on. An invalid value, or a setting that
/// cannot be read, counts as off: no request leaves unless the admin's choice is known.
pub async fn enabled(db: &Db) -> bool {
    crate::switch::on(db, ENABLED_KEY).await
}
