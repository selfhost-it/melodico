//! Two listeners who seek in long audio and leave it, a track and an audiobook, 50 times in all: the
//! ffmpeg processes, the slots and the descriptors come back to what listening from the start to the
//! end leaves. In a file of its own, since it counts the descriptors of the whole process.

mod common;
#[path = "common/marker.rs"]
mod marker;

use std::cell::Cell;
use std::time::{Duration, Instant};

use common::{Launch, TestApp};
use reqwest::{Client, Response};

const SLOTS: usize = 4;
/// Of each listener.
const CYCLES: u32 = 25;
const TRACK: &str = "/api/tracks/1/stream";
const BOOK: &str = "/api/audiobooks/1/files/1/stream";

/// What the transcodes hold.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    /// The ffmpeg processes that run or that nobody has waited for: the children of this test, whose
    /// thread starts no other.
    processes: usize,
    slots: usize,
    /// Without those of the database, which opens its connections on demand.
    descriptors: usize,
}

impl Held {
    fn now(app: &TestApp) -> Self {
        let children = std::fs::read_to_string("/proc/thread-self/children").unwrap();
        let (free, _) = app.state.transcoder.as_ref().unwrap().usage();
        let descriptors = std::fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(|fd| std::fs::read_link(fd.unwrap().path()).ok())
            .filter(|file| !file.to_string_lossy().contains("melodico.db"));
        Held {
            processes: children.split_whitespace().count(),
            slots: SLOTS - free,
            descriptors: descriptors.count(),
        }
    }

    fn max(self, other: Self) -> Self {
        Held {
            processes: self.processes.max(other.processes),
            slots: self.slots.max(other.slots),
            descriptors: self.descriptors.max(other.descriptors),
        }
    }
}

/// The app and two listeners.
async fn listeners() -> (TestApp, Client, Client) {
    let app = TestApp::launch(Launch {
        slots: SLOTS,
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    marker::library_and_book(&app).await;
    let (_, anna) = app.user("anna", "listener").await;
    let (_, bruno) = app.user("bruno", "listener").await;
    (app, anna, bruno)
}

/// Opens `path` with `query` and takes up to `limit` bytes, with a `pause` after each chunk: the
/// stream, still open, and the bytes taken. `most` keeps the most that was held meanwhile.
async fn listen(
    (app, client, path): (&TestApp, &Client, &str),
    query: &str,
    (limit, pause): (usize, Duration),
    most: &Cell<Held>,
) -> (Response, usize) {
    let url = app.url(&format!("{path}?{query}"));
    let mut stream = client.get(url).send().await.unwrap();
    assert_eq!(stream.status(), 200, "{path}?{query}");
    let mut taken = 0;
    loop {
        most.set(most.get().max(Held::now(app)));
        if taken >= limit {
            return (stream, taken);
        }
        let Some(chunk) = stream.chunk().await.unwrap() else {
            return (stream, taken);
        };
        taken += chunk.len();
        tokio::time::sleep(pause).await;
    }
}

/// The seeks of one listener, who leaves a stream once the next one is open, as the web player does:
/// before its first chunk, after reading slowly, halfway through the last minute. One request in four
/// goes before its answer.
async fn interrupt(listener: (&TestApp, &Client, &str), most: &Cell<Held>) {
    let (app, client, path) = listener;
    let mut open = None;
    for cycle in 0..CYCLES {
        let seek = cycle * 97 % 480;
        let (offset, limit, pause) = match cycle % 4 {
            0 => {
                let url = app.url(&format!("{path}?quality=320&offset={seek}"));
                let _ =
                    tokio::time::timeout(Duration::from_millis(5), client.get(url).send()).await;
                continue;
            }
            1 => (seek, 0, 0),
            2 => (seek, 5_000, 150),
            _ => (480, 1_200_000, 0),
        };
        let query = format!("quality=320&offset={offset}");
        let limits = (limit, Duration::from_millis(pause));
        let (stream, taken) = listen(listener, &query, limits, most).await;
        assert!(taken >= limit, "{taken} of {limit} bytes");
        drop(open.replace(stream));
    }
}

#[tokio::test]
async fn fifty_seeks_and_interruptions_leave_nothing_behind() {
    let (app, anna, bruno) = listeners().await;
    let (track, book) = ((&app, &anna, TRACK), (&app, &bruno, BOOK));

    // Two minutes, 4.8 MB, to the end.
    let (query, whole) = ("quality=320&offset=420", (usize::MAX, Duration::ZERO));
    let linear = Cell::default();
    let ((_, track_bytes), (_, book_bytes)) = tokio::join!(
        listen(track, query, whole, &linear),
        listen(book, query, whole, &linear)
    );
    assert!(track_bytes >= 4_800_000 && book_bytes == track_bytes);
    let idle = Held::now(&app);
    assert_eq!((idle.processes, idle.slots), (0, 0), "{idle:?}");

    let interrupted = Cell::default();
    tokio::join!(
        interrupt(track, &interrupted),
        interrupt(book, &interrupted)
    );
    let left = Instant::now();
    let end = loop {
        let now = Held::now(&app);
        let free = (now.processes, now.slots) == (0, 0);
        if free && now.descriptors <= idle.descriptors {
            break now;
        }
        assert!(
            left.elapsed() < Duration::from_secs(5),
            "{now:?} left, {idle:?} before"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    println!("linear: at most {:?}, then {idle:?}", linear.get());
    println!(
        "{} interruptions: at most {:?}, then {end:?} after {:?}",
        2 * CYCLES,
        interrupted.get(),
        left.elapsed()
    );
    let metrics = melodico_core::metrics::metrics().render(&app.db);
    for expected in [
        "melodico_transcode_slots_in_use 0",
        "melodico_transcode_waiting 0",
        r#"melodico_transcode_processes_active{profile="mp3_320"} 0"#,
    ] {
        assert!(metrics.lines().any(|line| line == expected), "{expected}");
    }
    let count = |prefix: &str| {
        metrics
            .lines()
            .filter(|line| line.starts_with(prefix))
            .map(|line| line.rsplit_once(' ').unwrap().1.parse::<u64>().unwrap())
            .sum::<u64>()
    };
    let started = count("melodico_transcode_admissions_total{result=\"admitted\"}");
    assert!(started >= 2);
    assert_eq!(count("melodico_transcode_processes_total{"), started);
    assert_eq!(count("melodico_transcode_process_seconds_count{"), started);
    assert!(count("melodico_transcode_first_output_seconds_count{") >= 2);
    assert_eq!(
        count("melodico_transcode_processes_total{profile=\"mp3_320\",result=\"exit_error\"}"),
        0
    );
    app.stop().await;
}
