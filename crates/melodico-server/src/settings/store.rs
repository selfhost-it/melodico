//! The settings of the UI in the `settings` table: read with the readers of the code that uses
//! them, so the page shows what applies, and checked before they are written.

use std::ops::RangeInclusive;

use jiff::civil::{Time, Weekday};
use melodico_core::ai::usage::{self, LIMIT_MAX};
use melodico_core::backup;
use melodico_core::db::Db;
use melodico_core::jobs::schedule::{self, Schedule};
use melodico_providers::{deezer, openlibrary};
use melodico_scanner::{cleanup, watch};
use serde_json::json;

use super::{Backup, Change, Day, Deezer, Library, OpenLibrary, Radio, Settings};
use crate::error::ApiError;

const SCAN: &str = "schedule.scan";
const BACKUP: &str = "schedule.backup";
const RADIO: &str = "schedule.radio";

const KEEP_RANGE: RangeInclusive<u32> = 1..=365;
const DAYS_RANGE: RangeInclusive<u32> = 0..=3650;

/// Every setting as it applies now: a value never set, or not valid, gives its default.
pub(super) async fn load(db: &Db) -> Result<Settings, ApiError> {
    let missing_days = {
        let mut connection = db.read().acquire().await.map_err(ApiError::internal)?;
        cleanup::missing_days(&mut connection)
            .await
            .map_err(ApiError::internal)?
    };
    let (radio_time, radio) = when(db, RADIO).await;
    let radio_day = match radio {
        Schedule::Weekly(day, _) => day,
        // Only a value written by hand makes the catalog daily: the page shows the default day.
        Schedule::Daily(_) => Weekday::Sunday,
    };
    let mut tx = db.read().begin().await.map_err(ApiError::internal)?;
    let mode = melodico_core::settings::value_on(&mut tx, super::LYRICS_MODE)
        .await
        .map(super::mode)
        .map_err(ApiError::internal)?;
    let storage = melodico_core::settings::storage::load(&mut tx)
        .await
        .map_err(ApiError::internal)?;
    tx.commit().await.map_err(ApiError::internal)?;
    Ok(Settings {
        library: Library {
            scan_time: when(db, SCAN).await.0,
            watch: watch::enabled(db).await,
            missing_days: u32::try_from(missing_days).unwrap_or(u32::MAX),
        },
        backup: Backup {
            time: when(db, BACKUP).await.0,
            keep: u32::try_from(backup::keep(db).await).unwrap_or(u32::MAX),
        },
        deezer: Deezer {
            enabled: deezer::enabled(db).await,
        },
        openlibrary: OpenLibrary {
            enabled: openlibrary::enabled(db).await,
        },
        lyrics: super::LyricsSettings { mode },
        storage,
        radio: Radio {
            weekday: day_of(radio_day),
            time: radio_time,
        },
        ai: usage::limits(db).await,
    })
}

/// The time of the schedule `key`, as `HH:MM`, and the schedule.
async fn when(db: &Db, key: &str) -> (String, Schedule) {
    let schedule = schedule::current(db, key)
        .await
        .expect("a key of the scheduler");
    let (Schedule::Daily(time) | Schedule::Weekly(_, time)) = schedule;
    (hhmm(time), schedule)
}

fn hhmm(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

fn day_of(day: Weekday) -> Day {
    match day {
        Weekday::Monday => Day::Monday,
        Weekday::Tuesday => Day::Tuesday,
        Weekday::Wednesday => Day::Wednesday,
        Weekday::Thursday => Day::Thursday,
        Weekday::Friday => Day::Friday,
        Weekday::Saturday => Day::Saturday,
        Weekday::Sunday => Day::Sunday,
    }
}

/// The rows of `settings` that `change` writes, as `(key, JSON value)`; else what is wrong, for
/// the admin.
pub(super) fn values(change: &Change) -> Result<Vec<(&'static str, String)>, String> {
    let mut values = Vec::new();
    if let Some(library) = &change.library {
        let time = valid_time(&library.scan_time, "library.scan_time")?;
        values.push((SCAN, json!({ "time": time }).to_string()));
        values.push((watch::SETTING, library.watch.to_string()));
        let days = within(library.missing_days, &DAYS_RANGE, "library.missing_days")?;
        values.push((cleanup::MISSING_DAYS, days));
    }
    if let Some(backup) = &change.backup {
        let time = valid_time(&backup.time, "backup.time")?;
        values.push((BACKUP, json!({ "time": time }).to_string()));
        values.push((
            backup::KEEP_KEY,
            within(backup.keep, &KEEP_RANGE, "backup.keep")?,
        ));
    }
    if let Some(deezer) = &change.deezer {
        values.push((deezer::ENABLED_KEY, deezer.enabled.to_string()));
    }
    if let Some(provider) = &change.openlibrary {
        values.push((openlibrary::ENABLED_KEY, provider.enabled.to_string()));
    }
    if let Some(lyrics) = &change.lyrics {
        values.push((super::LYRICS_MODE, json!(lyrics.mode).to_string()));
    }
    if let Some(radio) = &change.radio {
        let time = valid_time(&radio.time, "radio.time")?;
        let value = json!({ "weekday": radio.weekday, "time": time });
        values.push((RADIO, value.to_string()));
    }
    if let Some(ai) = &change.ai {
        let range = 0..=LIMIT_MAX;
        within(ai.user_text, &range, "ai.user_text")?;
        within(ai.user_images, &range, "ai.user_images")?;
        within(ai.server_text, &range, "ai.server_text")?;
        within(ai.server_images, &range, "ai.server_images")?;
        values.push((usage::LIMITS_KEY, json!(ai).to_string()));
    }
    Ok(values)
}

/// `value` if it is a time `HH:MM`, from 00:00 to 23:59.
fn valid_time<'a>(value: &'a str, field: &str) -> Result<&'a str, String> {
    let b = value.as_bytes();
    let digits =
        b.len() == 5 && b[2] == b':' && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit());
    let number = |i: usize| (b[i] - b'0') * 10 + (b[i + 1] - b'0');
    if digits && number(0) < 24 && number(3) < 60 {
        Ok(value)
    } else {
        Err(format!("{field}: a time HH:MM, from 00:00 to 23:59"))
    }
}

/// `value` as JSON, if it is in `range`.
fn within(value: u32, range: &RangeInclusive<u32>, field: &str) -> Result<String, String> {
    if range.contains(&value) {
        Ok(value.to_string())
    } else {
        Err(format!(
            "{field}: from {} to {}",
            range.start(),
            range.end()
        ))
    }
}
