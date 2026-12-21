use super::{Duration, Instant, Limiter};
const MAX: usize = 40;
const WINDOW: Duration = Duration::from_secs(5);

#[tokio::test(start_paused = true)]
async fn never_more_than_max_requests_in_a_window() {
    let limiter = Limiter::new(MAX, WINDOW);
    let mut times = Vec::new();
    for _ in 0..MAX * 3 + 5 {
        limiter.acquire().await;
        times.push(Instant::now());
    }
    // The first MAX go at once, then each waits for the window of the one MAX before it.
    assert_eq!(times[MAX - 1], times[0]);
    for (i, time) in times.iter().enumerate().skip(MAX) {
        assert_eq!(*time - times[i - MAX], WINDOW, "request {i}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_quiet_limiter_does_not_wait() {
    let limiter = Limiter::new(MAX, WINDOW);
    for _ in 0..MAX {
        limiter.acquire().await;
    }
    tokio::time::advance(WINDOW).await;
    let start = Instant::now();
    limiter.acquire().await;
    assert_eq!(Instant::now(), start);
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_wait_frees_no_slot() {
    let limiter = Limiter::new(MAX, WINDOW);
    let start = Instant::now();
    for _ in 0..MAX {
        limiter.acquire().await;
    }
    // A caller gives up halfway through its wait, as a dropped request handler does.
    let cancelled = tokio::time::timeout(WINDOW / 2, limiter.acquire()).await;
    assert!(cancelled.is_err());
    // The next one still waits until the first request is WINDOW old.
    limiter.acquire().await;
    assert_eq!(Instant::now() - start, WINDOW);
}
