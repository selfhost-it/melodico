use std::cell::RefCell;
use std::pin::pin;
use std::time::Duration;

use futures_util::FutureExt;
use tokio::time::advance;
use tokio_util::sync::CancellationToken;

use super::sample;

#[tokio::test(start_paused = true)]
async fn a_stalled_task_reports_one_delay_without_catch_up_bursts() {
    let stopping = CancellationToken::new();
    let seen = RefCell::new(Vec::new());
    let mut timer = pin!(sample(&stopping, |delay, skipped| {
        seen.borrow_mut().push((delay, skipped));
    }));
    assert!(timer.as_mut().now_or_never().is_none());
    assert!(seen.borrow().is_empty());
    advance(Duration::from_millis(3300)).await;
    assert!(timer.as_mut().now_or_never().is_none());
    assert_eq!(*seen.borrow(), [(Duration::from_millis(2300), 2)]);
    advance(Duration::from_millis(700)).await;
    assert!(timer.as_mut().now_or_never().is_none());
    assert_eq!(seen.borrow()[1], (Duration::ZERO, 0));
    advance(Duration::from_secs(3601)).await;
    assert!(timer.as_mut().now_or_never().is_none());
    assert_eq!(seen.borrow()[2], (Duration::from_secs(3600), 3600));
    advance(Duration::from_secs(1)).await;
    stopping.cancel();
    assert!(timer.as_mut().now_or_never().is_some());
    assert_eq!(seen.borrow().len(), 3);
}
