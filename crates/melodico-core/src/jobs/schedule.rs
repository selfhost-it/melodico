//! Daily and weekly schedules of jobs, kept in `settings` and read again at every check, in the
//! server's local time (the `TZ` variable).

use std::collections::BTreeSet;
use std::time::Duration;

use jiff::civil::{Time, Weekday, time};
use jiff::{Timestamp, ZonedDateTime};
use serde::Deserialize;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;

use super::{Jobs, StartError, Trigger};
use crate::config;
use crate::db::Db;

/// How often the schedules are checked: a job starts at most this long after its time.
const TICK: Duration = Duration::from_secs(30);
/// A backup or a scan older than this at start runs at once (seconds).
const CATCH_UP_AFTER: i64 = 24 * 60 * 60;
/// A clock that steps back further than this was wrong: the schedules go on from the new time
/// (seconds).
const CLOCK_RESET: i64 = 60 * 60;

/// When a job runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Daily(Time),
    Weekly(Weekday, Time),
}

/// A job that runs on a schedule.
struct Plan {
    kind: &'static str,
    /// Its key in `settings`.
    key: &'static str,
    default: Schedule,
    catch_up: CatchUp,
}

/// Whether a job runs at start: always when it never ended well, else when the last run that
/// ended well is older than [`CATCH_UP_AFTER`] and…
#[derive(Clone, Copy, PartialEq, Eq)]
enum CatchUp {
    Never,
    /// …a time of its schedule went by since: the server was off then.
    Missed,
    /// …whatever its schedule.
    Stale,
}

const PLANS: [Plan; 3] = [
    Plan {
        kind: "scan",
        key: "schedule.scan",
        default: Schedule::Daily(time(4, 0, 0, 0)),
        catch_up: CatchUp::Stale,
    },
    Plan {
        kind: "backup",
        key: "schedule.backup",
        default: Schedule::Daily(time(3, 30, 0, 0)),
        catch_up: CatchUp::Missed,
    },
    Plan {
        kind: "radio_catalog",
        key: "schedule.radio",
        default: Schedule::Weekly(Weekday::Sunday, time(5, 0, 0, 0)),
        catch_up: CatchUp::Never,
    },
];

impl Schedule {
    /// The first time of the schedule after `after`, in its time zone.
    pub fn next_after(self, after: &ZonedDateTime) -> ZonedDateTime {
        let (weekday, time) = match self {
            Schedule::Daily(time) => (None, time),
            Schedule::Weekly(weekday, time) => (Some(weekday), time),
        };
        let mut date = after.date();
        loop {
            if weekday.is_none_or(|weekday| date.weekday() == weekday)
                && let Ok(at) = date
                    .to_datetime(time)
                    .to_zoned_datetime(after.time_zone().clone())
                && at > *after
            {
                return at;
            }
            date = date.tomorrow().expect("a date before the year 9999");
        }
    }

    /// The schedule in a value of `settings`: `{"time": "04:00"}` every day,
    /// `{"weekday": "sunday", "time": "05:00"}` every week.
    pub fn parse(value: &str) -> Option<Self> {
        #[derive(Deserialize)]
        struct Stored {
            time: String,
            weekday: Option<String>,
        }
        let stored: Stored = serde_json::from_str(value).ok()?;
        let time = stored.time.parse().ok()?;
        match stored.weekday {
            None => Some(Schedule::Daily(time)),
            Some(name) => Some(Schedule::Weekly(weekday(&name)?, time)),
        }
    }
}

fn weekday(name: &str) -> Option<Weekday> {
    Some(match name {
        "monday" => Weekday::Monday,
        "tuesday" => Weekday::Tuesday,
        "wednesday" => Weekday::Wednesday,
        "thursday" => Weekday::Thursday,
        "friday" => Weekday::Friday,
        "saturday" => Weekday::Saturday,
        "sunday" => Weekday::Sunday,
        _ => return None,
    })
}

/// Starts the jobs of [`PLANS`] when their time comes.
struct Scheduler {
    jobs: Jobs,
    /// The time of the last check: a job runs when its next time after it has come.
    last: ZonedDateTime,
    /// Kinds whose time came while a job of the file watcher ran: they start at the next check.
    waiting: BTreeSet<&'static str>,
    /// False when no job starts at its time (`jobs.scheduled`): the test server of the web app.
    timed: bool,
}

impl Scheduler {
    /// Starts the jobs that catch up and never ended well, or whose last run that ended well is
    /// older than 24 hours, with a time of their schedule since if they catch up only what they
    /// missed. The partial scans, of the file watcher or of one folder, do not count.
    async fn catch_up(&mut self, now: &ZonedDateTime, restored: bool) {
        for plan in PLANS.iter().filter(|plan| plan.catch_up != CatchUp::Never) {
            // The restored history predates the safety backup. Do not overwrite it at startup.
            if restored && plan.kind == "backup" {
                continue;
            }
            let last = sqlx::query_scalar!(
                r#"SELECT max(finished_at) AS "last?: i64" FROM jobs
                   WHERE kind = ? AND state = 'done' AND triggered_by <> 'watcher'
                         AND triggered_by NOT LIKE '%:folder'"#,
                plan.kind
            )
            .fetch_one(self.jobs.0.db.read())
            .await;
            let missed = match last {
                Ok(None) => true,
                Ok(Some(last)) if plan.catch_up == CatchUp::Stale => {
                    now.timestamp().as_second() - last > CATCH_UP_AFTER
                }
                Ok(Some(last)) => {
                    let schedule = self.schedule(plan).await;
                    now.timestamp().as_second() - last > CATCH_UP_AFTER
                        && Timestamp::from_second(last).is_ok_and(|last| {
                            let last = last.to_zoned_datetime(now.time_zone().clone());
                            schedule.next_after(&last) <= *now
                        })
                }
                Err(e) => {
                    tracing::error!(kind = plan.kind, error = %e, "cannot read the last job");
                    false
                }
            };
            if missed {
                self.start(plan.kind).await;
            }
        }
    }

    /// Starts the jobs whose time came between the last check and `now`. A clock that steps back
    /// up to [`CLOCK_RESET`] runs nothing twice: the last check stays where it was until the clock
    /// passes it.
    async fn tick(&mut self, now: ZonedDateTime) {
        if !self.timed {
            return;
        }
        for plan in &PLANS {
            if self.waiting.contains(plan.kind)
                || self.schedule(plan).await.next_after(&self.last) <= now
            {
                self.start(plan.kind).await;
            }
        }
        let back = self.last.timestamp().as_second() - now.timestamp().as_second();
        if back > CLOCK_RESET {
            tracing::warn!(
                seconds = back,
                "the clock went back: the schedules go on from now"
            );
        }
        if !(0..=CLOCK_RESET).contains(&back) {
            self.last = now;
        }
    }

    /// The schedule of `plan` in `settings`, or its default.
    async fn schedule(&self, plan: &Plan) -> Schedule {
        read(&self.jobs.0.db, plan).await
    }

    /// Starts the job `kind`. If a partial scan holds its place (the file watcher, one folder), it waits
    /// for the next check; any other job of the kind running does its work.
    async fn start(&mut self, kind: &'static str) {
        self.waiting.remove(kind);
        match self.jobs.start(kind, Trigger::Schedule).await {
            Ok(id) => tracing::info!(job = id, kind, "scheduled job started"),
            // Each kind gets its work in its own module (scan, backup, radio catalog).
            Err(StartError::Unknown) => tracing::debug!(kind, "no work for the scheduled job"),
            Err(StartError::AlreadyRunning(id)) if self.partial(id).await => {
                tracing::info!(job = id, kind, "scheduled job waits for the watcher's job");
                self.waiting.insert(kind);
            }
            Err(StartError::AlreadyRunning(id)) => {
                tracing::info!(job = id, kind, "scheduled job already running");
            }
            Err(StartError::Db(e)) => {
                tracing::error!(kind, error = e, "cannot start the scheduled job");
            }
        }
    }

    /// True if the job `id` walks some folders only: the file watcher or one folder started it.
    async fn partial(&self, id: i64) -> bool {
        let found = sqlx::query_scalar!(
            r#"SELECT triggered_by = 'watcher' OR triggered_by LIKE '%:folder' AS "partial!: bool"
               FROM jobs WHERE id = ?"#,
            id
        )
        .fetch_optional(self.jobs.0.db.read())
        .await;
        found.unwrap_or_else(|e| {
            tracing::error!(job = id, error = %e, "cannot read the job");
            None
        }) == Some(true)
    }
}

/// The schedule kept under `key` in `settings` (`schedule.scan`, `schedule.backup` or
/// `schedule.radio`), or its default: the one the scheduler follows. None for another key.
pub async fn current(db: &Db, key: &str) -> Option<Schedule> {
    let plan = PLANS.iter().find(|plan| plan.key == key)?;
    Some(read(db, plan).await)
}

/// The schedule of `plan` in `settings`, or its default.
async fn read(db: &Db, plan: &Plan) -> Schedule {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", plan.key)
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(None) => plan.default,
        Ok(Some(value)) => Schedule::parse(&value).unwrap_or_else(|| {
            tracing::warn!(
                key = plan.key,
                value,
                "invalid schedule: the default applies"
            );
            plan.default
        }),
        Err(e) => {
            tracing::error!(key = plan.key, error = %e, "cannot read the schedule");
            plan.default
        }
    }
}

/// Runs the schedules until `stop`: first a backup missed while the server was off and a scan if
/// the last one is older than a day, then a check every [`TICK`], which starts nothing unless
/// `config.scheduled`.
pub async fn run(jobs: Jobs, stop: CancellationToken, config: config::Jobs, restored: bool) {
    for plan in &PLANS {
        if jobs.0.kinds.contains_key(plan.kind) {
            crate::metrics::metrics().scheduled(plan.kind, config.scheduled);
        }
    }
    let now = ZonedDateTime::now();
    let mut scheduler = Scheduler {
        jobs,
        last: now.clone(),
        waiting: BTreeSet::new(),
        timed: config.scheduled,
    };
    scheduler.catch_up(&now, restored).await;
    let mut ticks = tokio::time::interval(TICK);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = ticks.tick() => scheduler.tick(ZonedDateTime::now()).await,
        }
    }
}

#[cfg(test)]
mod tests;
