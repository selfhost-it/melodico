//! The calendar of the user: the start of the days, the week and the month in the time zone of the
//! user, and the local day and hour of a time.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

use crate::library::Error;

/// Now, in the time zone of the user.
#[derive(Clone, Debug)]
pub struct Clock {
    tz: TimeZone,
    now: Timestamp,
}

fn internal(e: &jiff::Error) -> Error {
    Error::Internal(format!("home clock: {e}"))
}

impl Clock {
    /// The clock of the IANA time zone `tz`, such as `Europe/Rome`, at `now` in Unix seconds.
    pub fn new(tz: &str, now: i64) -> Result<Clock, Error> {
        let tz = TimeZone::get(tz).map_err(|_| Error::Invalid("tz is not an IANA time zone"))?;
        let now = Timestamp::from_second(now).map_err(|e| internal(&e))?;
        Ok(Clock { tz, now })
    }

    /// The same time zone at a different instant.
    pub(super) fn at(&self, second: i64) -> Result<Self, Error> {
        Ok(Self {
            tz: self.tz.clone(),
            now: Timestamp::from_second(second).map_err(|e| internal(&e))?,
        })
    }

    /// Now, in Unix seconds.
    pub fn now(&self) -> i64 {
        self.now.as_second()
    }

    /// The local date of today.
    pub fn today(&self) -> Date {
        self.tz.to_datetime(self.now).date()
    }

    /// The number of today: the days from 1970-01-01 to the local date.
    pub fn day_number(&self) -> Result<i64, Error> {
        let days = self
            .today()
            .since(jiff::civil::date(1970, 1, 1))
            .map_err(|e| internal(&e))?;
        Ok(i64::from(days.get_days()))
    }

    /// `days` before `date`.
    pub fn days_before(date: Date, days: i64) -> Result<Date, Error> {
        date.checked_sub(Span::new().days(days))
            .map_err(|e| internal(&e))
    }

    /// The Monday of this week.
    pub fn monday(&self) -> Result<Date, Error> {
        let today = self.today();
        Clock::days_before(today, i64::from(today.weekday().to_monday_zero_offset()))
    }

    /// The start of `date` in Unix seconds: midnight, or the first time of the day when a change of
    /// the clock skips midnight.
    pub fn start_of(&self, date: Date) -> Result<i64, Error> {
        let start = date
            .to_zoned_datetime(self.tz.clone())
            .map_err(|e| internal(&e))?;
        Ok(start.timestamp().as_second())
    }

    /// The local day of the week, 0 for Monday, and the local hour of `second`.
    pub fn slot(&self, second: i64) -> Option<(usize, usize)> {
        let at = self.tz.to_datetime(Timestamp::from_second(second).ok()?);
        let day = usize::try_from(at.weekday().to_monday_zero_offset()).ok()?;
        Some((day, usize::try_from(at.hour()).ok()?))
    }
}

#[cfg(test)]
mod tests;
