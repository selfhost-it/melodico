//! Protection from an unmounted music folder: before it marks tracks missing, a scan
//! stops without touching anything when the folder is missing or empty, or when more than a
//! quarter of the tracks would go missing. An admin confirms a removal that is wanted.

use std::fmt;

use melodico_core::db::Db;
use serde::Serialize;
use sqlx::SqliteConnection;

/// The setting an admin sets to confirm a removal: the next scan applies it, and clears it.
pub const CONFIRM_REMOVAL: &str = "scan.confirm_removal";

/// The event for the admins when a scan stops.
pub const EVENT: &str = "library.unmounted";

/// Why a scan stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The music folder does not exist or cannot be read.
    Missing,
    /// The music folder has no audio file.
    Empty,
    /// More than 25% of the tracks present until now are missing.
    TooManyMissing,
}

/// A scan stopped by the guard: the data of the event [`EVENT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub reason: Reason,
    /// Tracks that would go missing.
    pub missing: usize,
    /// Tracks present until now.
    pub known: usize,
}

/// "the folder has no audio file; 83 of 83 tracks missing": for the logs and the error of the
/// scan, which the admins read.
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.reason {
            Reason::Missing => "the folder is missing or cannot be read",
            Reason::Empty => "the folder has no audio file",
            Reason::TooManyMissing => "more than a quarter of the tracks would go missing",
        };
        write!(
            f,
            "{reason}; {} of {} tracks missing",
            self.missing, self.known
        )
    }
}

/// The refusal of a scan that found `files` files, `missing` tracks missing of `known`, and
/// whose root was readable or not.
pub fn check(root_readable: bool, files: usize, missing: usize, known: usize) -> Option<Refusal> {
    let reason = if !root_readable {
        Reason::Missing
    } else if files == 0 {
        Reason::Empty
    } else if missing * 4 > known {
        Reason::TooManyMissing
    } else {
        return None;
    };
    Some(Refusal {
        reason,
        missing,
        known,
    })
}

/// Confirms the removal: the next scan marks the tracks missing even if it looks like an
/// unmounted folder.
pub async fn confirm_removal(db: &Db) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, 'true')
         ON CONFLICT (key) DO UPDATE SET value = 'true', updated_at = unixepoch()",
        CONFIRM_REMOVAL
    )
    .execute(db.write())
    .await?;
    Ok(())
}

/// True if an admin confirmed the removal; the confirmation is cleared, so it counts once.
pub async fn take_confirmation(db: &mut SqliteConnection) -> sqlx::Result<bool> {
    let value = sqlx::query_scalar!(
        "DELETE FROM settings WHERE key = ? RETURNING value",
        CONFIRM_REMOVAL
    )
    .fetch_optional(&mut *db)
    .await?;
    Ok(value.is_some_and(|v| v == "true"))
}

#[cfg(test)]
mod tests;
