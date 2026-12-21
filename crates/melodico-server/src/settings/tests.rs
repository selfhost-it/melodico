use melodico_core::ai::usage::Limits;

use super::store::values;
use super::{Backup, Change, Day, Deezer, Library, Radio};

fn library(scan_time: &str, missing_days: u32) -> Change {
    Change {
        library: Some(Library {
            scan_time: scan_time.to_owned(),
            watch: false,
            missing_days,
        }),
        ..Change::default()
    }
}

fn backup(time: &str, keep: u32) -> Change {
    Change {
        backup: Some(Backup {
            time: time.to_owned(),
            keep,
        }),
        ..Change::default()
    }
}

#[test]
fn each_section_writes_the_keys_its_readers_use() {
    assert_eq!(
        values(&library("03:15", 0)).unwrap(),
        [
            ("schedule.scan", r#"{"time":"03:15"}"#.to_owned()),
            ("scan.watch", "false".to_owned()),
            ("scan.missing_days", "0".to_owned()),
        ]
    );
    assert_eq!(
        values(&backup("23:59", 365)).unwrap(),
        [
            ("schedule.backup", r#"{"time":"23:59"}"#.to_owned()),
            ("backup.keep", "365".to_owned()),
        ]
    );
    let change = Change {
        deezer: Some(Deezer { enabled: false }),
        openlibrary: Some(super::OpenLibrary { enabled: false }),
        radio: Some(Radio {
            weekday: Day::Saturday,
            time: "00:00".to_owned(),
        }),
        ..Change::default()
    };
    assert_eq!(
        values(&change).unwrap(),
        [
            ("deezer.enabled", "false".to_owned()),
            ("openlibrary.enabled", "false".to_owned()),
            (
                "schedule.radio",
                r#"{"time":"00:00","weekday":"saturday"}"#.to_owned()
            ),
        ]
    );
    assert_eq!(values(&Change::default()).unwrap(), []);
}

#[test]
fn values_out_of_range_are_refused() {
    for time in [
        "24:00", "04:60", "4:00", "04:00:00", "+4:00", "04.00", "", "０4:00",
    ] {
        let error = values(&backup(time, 7)).unwrap_err();
        assert!(error.starts_with("backup.time:"), "{time}: {error}");
        let error = values(&library(time, 30)).unwrap_err();
        assert!(error.starts_with("library.scan_time:"), "{time}: {error}");
    }
    assert_eq!(
        values(&backup("03:30", 0)).unwrap_err(),
        "backup.keep: from 1 to 365"
    );
    assert!(values(&backup("03:30", 366)).is_err());
    let ai = |server_images| Change {
        ai: Some(Limits {
            server_images,
            ..Limits::default()
        }),
        ..Change::default()
    };
    assert_eq!(
        values(&ai(100_001)).unwrap_err(),
        "ai.server_images: from 0 to 100000"
    );
    assert_eq!(
        values(&ai(0)).unwrap(),
        [(
            "ai.limits",
            r#"{"server_images":0,"server_text":500,"user_images":10,"user_text":50}"#.to_owned()
        )]
    );
    assert_eq!(
        values(&library("04:00", 3651)).unwrap_err(),
        "library.missing_days: from 0 to 3650"
    );
}
