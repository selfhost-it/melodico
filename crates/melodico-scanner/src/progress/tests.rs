use std::sync::Mutex;

use melodico_core::jobs::Progress;

use super::{Observer, Status};
use crate::scan::Report;

#[derive(Default)]
struct Last(Mutex<Option<Progress>>);

impl Observer for Last {
    fn report(&self, progress: Progress) {
        *self.0.lock().unwrap() = Some(progress);
    }

    fn cancelled(&self) -> bool {
        false
    }
}

impl Last {
    fn percent(&self) -> u8 {
        self.0.lock().unwrap().as_ref().unwrap().percent
    }
}

#[test]
fn the_walk_is_measured_against_the_estimate() {
    let last = Last::default();
    let mut status = Status::new(&last, Some(1000));
    status.walked = 500;
    status.send(&Report::default(), false);
    assert_eq!(last.percent(), 25);
    // The walk found more files than the estimate: never 100% before the end.
    status.walked = 3000;
    status.send(&Report::default(), false);
    assert_eq!(last.percent(), 99);
    status.files = Some(3000);
    status.done = 1500;
    status.send(&Report::default(), false);
    assert_eq!(last.percent(), 75);
    status.send(&Report::default(), true);
    assert_eq!(last.percent(), 100);
}

#[test]
fn without_an_estimate_the_walk_shows_no_progress() {
    let last = Last::default();
    let mut status = Status::new(&last, None);
    status.walked = 10;
    status.send(&Report::default(), false);
    assert_eq!(last.percent(), 0);
}

#[test]
fn the_counters_say_what_changed() {
    let last = Last::default();
    let report = Report {
        added: 30,
        changed: 2,
        moved: 1,
        missing: 4,
        ..Report::default()
    };
    let mut status = Status::new(&last, None);
    status.walked = 40;
    status.done = 25;
    status.albums_added = 3;
    status.send(&report, false);
    let progress = last.0.lock().unwrap().clone().unwrap();
    let counters: Vec<(&str, u64)> = progress
        .counters
        .iter()
        .map(|(name, n)| (name.as_str(), *n))
        .collect();
    assert_eq!(
        counters,
        [
            ("albums_added", 3),
            ("files", 40),
            ("files_done", 25),
            ("tracks_added", 30),
            ("tracks_changed", 3),
            ("tracks_removed", 4),
        ]
    );
}
