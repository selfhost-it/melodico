use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use jiff::civil::{Weekday, date, time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use tempfile::TempDir;

use serde_json::json;

use super::{Schedule, Scheduler};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::events::Events;
use crate::jobs::{JobFn, Jobs, Trigger};

/// A time of the simulated clock, at UTC+1: 2026-12-07 is a Monday.
fn at(datetime: &str) -> ZonedDateTime {
    format!("{datetime}+01:00[+01:00]").parse().expect("a time")
}

/// A scheduler whose last check was at `last`, with jobs that end at once.
async fn scheduler(last: &str) -> (TempDir, Db, Scheduler) {
    let (dir, db) = temp_db().await;
    let done: JobFn = Arc::new(|_| Box::pin(async { Ok(()) }));
    let kinds = ["scan", "backup", "radio_catalog"].map(|kind| (kind, done.clone()));
    let jobs = Jobs::new(db.clone(), Events::default(), kinds)
        .await
        .expect("the jobs");
    let scheduler = Scheduler {
        jobs,
        last: at(last),
        waiting: BTreeSet::new(),
        timed: true,
    };
    (dir, db, scheduler)
}

/// The backups started so far, once every job has ended.
async fn backups(db: &Db) -> usize {
    started(db).await.iter().filter(|k| *k == "backup").count()
}

/// Inserts a job of `kind` that ended well `hours_ago` before `now`.
async fn ended(db: &Db, kind: &str, trigger: &str, now: &ZonedDateTime, hours_ago: i64) {
    let finished = now.timestamp().as_second() - hours_ago * 3600;
    sqlx::query!(
        "INSERT INTO jobs (kind, state, finished_at, triggered_by) VALUES (?, 'done', ?, ?)",
        kind,
        finished,
        trigger
    )
    .execute(db.write())
    .await
    .unwrap();
}

/// The kinds of the jobs started so far, once they have all ended.
async fn started(db: &Db) -> Vec<String> {
    for _ in 0..500 {
        let running = sqlx::query_scalar!("SELECT count(*) FROM jobs WHERE state = 'running'")
            .fetch_one(db.read())
            .await
            .unwrap();
        if running == 0 {
            return sqlx::query_scalar!("SELECT kind FROM jobs ORDER BY id")
                .fetch_all(db.read())
                .await
                .unwrap();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("jobs still running");
}

async fn set(db: &Db, key: &str, value: &str) {
    sqlx::query!(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        key,
        value
    )
    .execute(db.write())
    .await
    .unwrap();
}

#[test]
fn the_next_time_follows_the_schedule() {
    let daily = Schedule::Daily(time(4, 0, 0, 0));
    assert_eq!(
        daily.next_after(&at("2026-12-07T03:00")),
        at("2026-12-07T04:00")
    );
    assert_eq!(
        daily.next_after(&at("2026-12-07T04:00")),
        at("2026-12-08T04:00")
    );
    let weekly = Schedule::Weekly(Weekday::Sunday, time(5, 0, 0, 0));
    assert_eq!(
        weekly.next_after(&at("2026-12-07T03:00")),
        at("2026-12-13T05:00")
    );
    assert_eq!(
        weekly.next_after(&at("2026-12-13T05:00")),
        at("2026-12-20T05:00")
    );
}

#[test]
fn schedules_are_read_from_settings() {
    assert_eq!(
        Schedule::parse(r#"{"time": "04:00"}"#),
        Some(Schedule::Daily(time(4, 0, 0, 0)))
    );
    assert_eq!(
        Schedule::parse(r#"{"weekday": "sunday", "time": "05:30"}"#),
        Some(Schedule::Weekly(Weekday::Sunday, time(5, 30, 0, 0)))
    );
    for invalid in [
        r#"{"time": "25:00"}"#,
        r#"{"weekday": "someday", "time": "05:00"}"#,
        "{}",
    ] {
        assert_eq!(Schedule::parse(invalid), None, "{invalid}");
    }
}

/// A time changed from the UI applies at the next check, without a restart.
#[tokio::test]
async fn a_new_time_applies_at_the_next_check() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T02:00").await;
    set(&db, "schedule.backup", r#"{"time": "02:10"}"#).await;
    assert_eq!(
        super::current(&db, "schedule.backup").await,
        Some(Schedule::Daily(time(2, 10, 0, 0)))
    );
    scheduler.tick(at("2026-12-07T02:10:20")).await;
    assert_eq!(started(&db).await, ["backup"]);
}

#[tokio::test]
async fn jobs_start_at_their_time() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:00").await;
    scheduler.tick(at("2026-12-07T03:29:50")).await;
    assert_eq!(started(&db).await, Vec::<String>::new());
    scheduler.tick(at("2026-12-07T03:30:20")).await;
    assert_eq!(started(&db).await, ["backup"]);
    scheduler.tick(at("2026-12-07T03:59:50")).await;
    scheduler.tick(at("2026-12-07T04:00:20")).await;
    scheduler.tick(at("2026-12-07T04:00:50")).await;
    assert_eq!(started(&db).await, ["backup", "scan"]);
    // Off from Monday to Sunday morning: each job runs once, the weekly radio catalog too.
    scheduler.tick(at("2026-12-13T05:00:10")).await;
    assert_eq!(
        started(&db).await,
        ["backup", "scan", "scan", "backup", "radio_catalog"]
    );
}

/// `jobs.scheduled = false` (the test server of the web app): no time starts a job.
#[tokio::test]
async fn no_job_starts_at_its_time_when_the_schedules_are_off() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:00").await;
    scheduler.timed = false;
    scheduler.tick(at("2026-12-13T05:00:10")).await;
    assert_eq!(started(&db).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_new_time_applies_without_a_restart() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:00").await;
    set(&db, "schedule.scan", r#"{"time": "03:10"}"#).await;
    scheduler.tick(at("2026-12-07T03:10:20")).await;
    assert_eq!(started(&db).await, ["scan"]);
    // A time that has passed today runs tomorrow.
    set(&db, "schedule.scan", r#"{"time": "03:05"}"#).await;
    scheduler.tick(at("2026-12-07T03:20:00")).await;
    assert_eq!(started(&db).await, ["scan"]);
    scheduler.tick(at("2026-12-08T03:00:00")).await;
    assert_eq!(started(&db).await, ["scan", "backup"]);
    scheduler.tick(at("2026-12-08T03:05:20")).await;
    assert_eq!(started(&db).await, ["scan", "backup", "scan"]);
}

#[tokio::test]
async fn an_invalid_schedule_keeps_the_default() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:59").await;
    set(&db, "schedule.scan", r#"{"time": "25:00"}"#).await;
    scheduler.tick(at("2026-12-07T04:00:20")).await;
    assert_eq!(started(&db).await, ["scan"]);
}

#[tokio::test]
async fn a_backup_missed_for_a_day_runs_at_start() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T10:00").await;
    let now = at("2026-12-07T10:00");
    // Never backed up.
    scheduler.catch_up(&now, false).await;
    assert_eq!(backups(&db).await, 1);
    for (hours_ago, runs) in [(23, false), (25, true)] {
        sqlx::query!("DELETE FROM jobs")
            .execute(db.write())
            .await
            .unwrap();
        ended(&db, "backup", "schedule", &now, hours_ago).await;
        scheduler.catch_up(&now, false).await;
        let expected = if runs { 2 } else { 1 };
        assert_eq!(
            backups(&db).await,
            expected,
            "last backup {hours_ago} h ago"
        );
    }
}

#[tokio::test]
async fn a_weekly_backup_catches_up_only_after_its_time() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-09T10:00").await;
    set(
        &db,
        "schedule.backup",
        r#"{"weekday": "sunday", "time": "03:30"}"#,
    )
    .await;
    let sunday = at("2026-12-06T03:31");
    ended(&db, "backup", "schedule", &sunday, 0).await;
    // Wednesday: more than 24 hours, but no Sunday went by.
    scheduler.catch_up(&at("2026-12-09T10:00"), false).await;
    assert_eq!(backups(&db).await, 1);
    // The next Sunday, after 03:30: the server was off at the time.
    scheduler.catch_up(&at("2026-12-13T10:00"), false).await;
    assert_eq!(backups(&db).await, 2);
}

#[tokio::test]
async fn a_scan_runs_at_start_when_the_last_full_one_is_a_day_old() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T10:00").await;
    let now = at("2026-12-07T10:00");
    let scans = |kinds: Vec<String>| kinds.iter().filter(|k| *k == "scan").count();
    // Never scanned.
    scheduler.catch_up(&now, false).await;
    assert_eq!(scans(started(&db).await), 1);
    // (full scan hours ago, partial scan hours ago and who started it, runs)
    for (full, partial, runs) in [
        (23, None, false),
        (25, None, true),
        (25, Some((1, "watcher")), true),
        (25, Some((1, "user:1:folder")), true),
        (25, Some((1, "user:1")), false),
    ] {
        sqlx::query!("DELETE FROM jobs")
            .execute(db.write())
            .await
            .unwrap();
        ended(&db, "scan", "schedule", &now, full).await;
        if let Some((hours_ago, by)) = partial {
            ended(&db, "scan", by, &now, hours_ago).await;
        }
        let before = scans(started(&db).await);
        scheduler.catch_up(&now, false).await;
        let expected = before + usize::from(runs);
        assert_eq!(
            scans(started(&db).await),
            expected,
            "full scan {full} h ago"
        );
    }
}

#[tokio::test]
async fn a_scheduled_scan_waits_for_a_partial_scan_of_the_watcher() {
    let (_dir, db) = temp_db().await;
    // Jobs with parameters run until they are cancelled.
    let work: JobFn = Arc::new(|job| {
        Box::pin(async move {
            if !job.params().is_null() {
                job.cancelled().await;
            }
            Ok(())
        })
    });
    let jobs = Jobs::new(db.clone(), Events::default(), [("scan", work)])
        .await
        .expect("the jobs");
    let mut scheduler = Scheduler {
        jobs: jobs.clone(),
        last: at("2026-12-07T03:59:50"),
        waiting: BTreeSet::new(),
        timed: true,
    };
    let triggers = || async {
        started(&db).await;
        sqlx::query_scalar!("SELECT triggered_by FROM jobs ORDER BY id")
            .fetch_all(db.read())
            .await
            .unwrap()
    };
    let folders = json!({"folders": ["A"]});
    jobs.start_with("scan", Trigger::Watcher, folders.clone())
        .await
        .unwrap();
    scheduler.tick(at("2026-12-07T04:00:10")).await;
    jobs.cancel("scan").await;
    started(&db).await;
    scheduler.tick(at("2026-12-07T04:00:40")).await;
    assert_eq!(triggers().await, ["watcher", "schedule"]);
    // A full scan of an admin does the work of the scheduled one.
    jobs.start_with("scan", Trigger::User(1), folders)
        .await
        .unwrap();
    scheduler.tick(at("2026-12-08T04:00:10")).await;
    jobs.cancel("scan").await;
    started(&db).await;
    scheduler.tick(at("2026-12-08T04:00:40")).await;
    assert_eq!(triggers().await, ["watcher", "schedule", "user:1"]);
}

#[tokio::test]
async fn a_clock_that_steps_back_runs_nothing_twice() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:29").await;
    scheduler.tick(at("2026-12-07T03:31")).await;
    scheduler.tick(at("2026-12-07T03:20")).await;
    scheduler.tick(at("2026-12-07T03:31:30")).await;
    assert_eq!(started(&db).await, ["backup"]);
}

#[tokio::test]
async fn a_clock_that_steps_back_a_day_goes_on_from_the_new_time() {
    let (_dir, db, mut scheduler) = scheduler("2026-12-07T03:29").await;
    scheduler.tick(at("2026-12-07T03:31")).await;
    // The clock was a day ahead: the schedules go on from the right time.
    scheduler.tick(at("2026-12-06T03:40")).await;
    scheduler.tick(at("2026-12-06T04:00:20")).await;
    assert_eq!(started(&db).await, ["backup", "scan"]);
}

#[test]
fn daylight_saving_changes_neither_skip_nor_repeat_a_day() {
    let rome = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").expect("a time zone");
    let local = |day, hour| {
        day_at(day, hour)
            .to_zoned_datetime(rome.clone())
            .expect("a time")
    };
    let utc = |text: &str| text.parse::<Timestamp>().expect("a timestamp");
    let daily = Schedule::Daily(time(2, 30, 0, 0));
    // 02:30 does not exist on 29 March: the job runs an hour later, at 03:30 summer time.
    let spring = daily.next_after(&local(date(2026, 3, 29), 1));
    assert_eq!(spring.timestamp(), utc("2026-03-29T01:30:00Z"));
    // 02:30 comes twice on 25 October: the job runs at the first one only.
    let autumn = daily.next_after(&local(date(2026, 10, 25), 1));
    assert_eq!(autumn.timestamp(), utc("2026-10-25T00:30:00Z"));
    let next = daily.next_after(&autumn);
    assert_eq!(next.timestamp(), utc("2026-10-26T01:30:00Z"));
}

fn day_at(day: jiff::civil::Date, hour: i8) -> jiff::civil::DateTime {
    day.to_datetime(time(hour, 0, 0, 0))
}

#[tokio::test]
async fn a_restore_skips_only_the_startup_backup() {
    let now = at("2026-12-09T03:00");
    let (_dir, db, mut scheduler) = scheduler("2026-12-09T03:00").await;
    scheduler.catch_up(&now, true).await;
    assert_eq!(started(&db).await, ["scan"]);
    scheduler.tick(at("2026-12-09T03:31")).await;
    assert_eq!(backups(&db).await, 1);
}
