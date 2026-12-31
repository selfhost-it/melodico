//! Protection from an unmounted music folder: before it marks tracks missing, a scan
//! stops without touching anything when the folder is missing or empty, or when more than a
//! quarter of the tracks would go missing. An admin confirms a removal that is wanted.

use std::fmt;

use melodico_core::db::Db;
use melodico_core::jobs::Job;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

/// The setting an admin sets to confirm a removal: the next scan applies it, and clears it.
pub const CONFIRM_REMOVAL: &str = "scan.confirm_removal";
pub(crate) const CONFIRM_AUDIOBOOK_REMOVAL: &str = "scan.confirm_audiobook_removal";

/// The event for the admins when a scan stops.
pub const EVENT: &str = "library.unmounted";

/// The event for the admins when a scan of the whole folder ends well: what [`EVENT`] told is over.
pub const MOUNTED: &str = "library.mounted";

/// Why a scan stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[schema(as = ScanRefusalReason)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The music folder does not exist or cannot be read.
    Missing,
    /// The music folder has no audio file.
    Empty,
    /// More than 25% of the tracks present until now are missing.
    TooManyMissing,
}

impl Reason {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Missing => "unavailable",
            Self::Empty => "empty",
            Self::TooManyMissing => "too_many_missing",
        }
    }
}

/// A scan stopped by the guard: the data of the event [`EVENT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
#[schema(as = ScanRefusal)]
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

/// A full job runs both roots but the administrator approves just one of them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Root {
    Music,
    Audiobooks,
}

impl Root {
    fn name(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Audiobooks => "audiobooks",
        }
    }

    /// The job parameters are in memory only. A busy or cancelled job leaves no permission behind.
    pub fn confirmation(self, job_id: i64, days: Option<i64>) -> Value {
        json!({"confirm": self.name(), "job_id": job_id, "missing_days": days})
    }

    /// Recheck the latest warning inside the new job in case another scan ran between
    /// the request and its start. The new walk must still observe this exact reason and counts.
    pub(super) async fn approved(self, db: &Db, job: &Job) -> Result<Option<Refusal>, String> {
        if job.params()["confirm"] != self.name() {
            return Ok(None);
        }
        let status = crate::job::admin_state(db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(job.params()["job_id"]
            .as_i64()
            .and_then(|id| status.confirmable(self, id)))
    }

    /// Each root records its own result, even if the other one has already stopped.
    pub(super) async fn record(self, db: &Db, job: &Job, refusal: Refusal) -> Result<(), String> {
        let path = format!("$.{}", self.name());
        let value = json!(refusal).to_string();
        let id = job.id();
        sqlx::query!(
            "UPDATE jobs SET scan_refusals = json_set(coalesce(scan_refusals, '{}'), ?, json(?))
             WHERE id = ?",
            path,
            value,
            id
        )
        .execute(db.write())
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Confirms the next full music scan may mark tracks missing.
pub async fn confirm_removal(db: &Db) -> sqlx::Result<()> {
    confirm(db, CONFIRM_REMOVAL).await
}

/// Confirms the next audiobook scan may mark books missing.
pub async fn confirm_audiobook_removal(db: &Db) -> sqlx::Result<()> {
    confirm(db, CONFIRM_AUDIOBOOK_REMOVAL).await
}

async fn confirm(db: &Db, key: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, 'true')
         ON CONFLICT (key) DO UPDATE SET value = 'true', updated_at = unixepoch()",
        key
    )
    .execute(db.write())
    .await?;
    Ok(())
}

/// True if an admin confirmed the removal; the confirmation is cleared, so it counts once.
pub async fn take_confirmation(db: &mut SqliteConnection) -> sqlx::Result<bool> {
    take_confirmation_for(db, CONFIRM_REMOVAL).await
}

pub(crate) async fn take_confirmation_for(
    db: &mut SqliteConnection,
    key: &str,
) -> sqlx::Result<bool> {
    let value = sqlx::query_scalar!("DELETE FROM settings WHERE key = ? RETURNING value", key)
        .fetch_optional(&mut *db)
        .await?;
    Ok(value.is_some_and(|v| v == "true"))
}

#[cfg(test)]
mod tests;
