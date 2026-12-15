use jiff::civil::date;

use super::*;

fn ts(text: &str) -> i64 {
    text.parse::<Timestamp>().expect("a timestamp").as_second()
}

#[test]
fn an_unknown_time_zone_is_invalid() {
    assert!(matches!(
        Clock::new("Mars/Olympus", 0),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn days_and_weeks_start_at_local_midnight() {
    // Wednesday 2026-12-09 23:30 UTC is Thursday 00:30 in Rome.
    let now = ts("2026-12-09T23:30:00Z");
    let rome = Clock::new("Europe/Rome", now).unwrap();
    assert_eq!(rome.now(), now);
    assert_eq!(rome.today(), date(2026, 12, 10));
    assert_eq!(rome.monday().unwrap(), date(2026, 12, 7));
    assert_eq!(
        rome.start_of(date(2026, 12, 1)).unwrap(),
        ts("2026-11-30T23:00:00Z")
    );
    let utc = Clock::new("UTC", now).unwrap();
    assert_eq!(utc.today(), date(2026, 12, 9));
    assert_eq!(
        utc.start_of(date(2026, 12, 7)).unwrap(),
        ts("2026-12-07T00:00:00Z")
    );
    let day = ts("2026-12-09T00:00:00Z") / 86_400;
    assert_eq!(utc.day_number().unwrap(), day);
    assert_eq!(rome.day_number().unwrap(), day + 1, "the local date");
    // A Monday is the start of its own week.
    let monday = Clock::new("UTC", ts("2026-12-07T08:00:00Z")).unwrap();
    assert_eq!(monday.monday().unwrap(), date(2026, 12, 7));
}

#[test]
fn a_slot_is_the_local_day_and_hour() {
    let now = ts("2026-12-10T12:00:00Z");
    // Thursday 20:15 UTC: Thursday 21:15 in Rome, Friday 01:45 in Kolkata (+05:30), Thursday
    // 15:15 in New York.
    let at = ts("2026-12-10T20:15:00Z");
    let slot = |tz: &str| Clock::new(tz, now).unwrap().slot(at);
    assert_eq!(slot("Europe/Rome"), Some((3, 21)));
    assert_eq!(slot("Asia/Kolkata"), Some((4, 1)));
    assert_eq!(slot("America/New_York"), Some((3, 15)));
}

#[test]
fn summer_time_moves_the_local_hour() {
    // On Sunday 2026-03-29 at 02:00 the clocks of Rome go to 03:00.
    let rome = Clock::new("Europe/Rome", ts("2026-03-30T00:00:00Z")).unwrap();
    assert_eq!(rome.slot(ts("2026-03-29T00:45:00Z")), Some((6, 1)));
    assert_eq!(rome.slot(ts("2026-03-29T01:00:00Z")), Some((6, 3)));
}
