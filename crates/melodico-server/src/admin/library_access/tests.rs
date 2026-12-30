use std::collections::BTreeMap;

use super::*;

#[tokio::test]
async fn cancelled_request_keeps_the_permit_and_records_the_real_probe() {
    let access = Arc::new(AccessChecks::default());
    let root = MediaRoot::Music;
    let (started, ready) = tokio::sync::oneshot::channel();
    let (finish, wait) = std::sync::mpsc::channel();
    let task = tokio::spawn(run(access.clone(), root, Some(Action::Select), move |_| {
        started.send(()).unwrap();
        wait.recv().unwrap();
        let report = probe::Report {
            checked_at: 21,
            root: Ok(()),
            folders: BTreeMap::new(),
        };
        (root.preliminary_at(None), Some(report))
    }));
    ready.await.unwrap();
    task.abort();
    assert!(matches!(task.await, Err(error) if error.is_cancelled()));
    let checks = access.for_root(root);
    assert!(checks.gate.try_lock().is_err());
    finish.send(()).unwrap();
    let _permit = checks.gate.lock().await;
    let probe = checks.history().last_probe.unwrap();
    assert!(probe.writable);
    assert_eq!(probe.checked_at, 21);
}

#[tokio::test(start_paused = true)]
async fn a_blocked_root_does_not_hide_the_other_library_or_erase_the_last_probe() {
    let access = AccessChecks::default();
    let music = MediaRoot::Music;
    let books = MediaRoot::Audiobooks;
    let checks = access.for_root(music);
    checks.history().last_probe = Some(MediaProbe {
        checked_at: 20,
        writable: true,
        failure: None,
        folders_checked: 1,
    });
    let _busy = checks.gate.lock().await;
    let blocked = bounded(&access, music, async {
        let _queued = checks.gate.lock().await;
        panic!("blocked operation should not run");
    });
    let available = bounded(&access, books, async {
        Ok(snapshot(
            books.preliminary_at(None),
            &access.for_root(books).history(),
        ))
    });
    let (left, right) = tokio::join!(blocked, available);
    let status = left.unwrap();
    assert_eq!(status.preliminary.access, RootAccess::Inconclusive);
    assert_eq!(status.preliminary.reason, Some(Reason::TimedOut));
    assert_eq!(status.last_probe.unwrap().checked_at, 20);
    assert_eq!(right.unwrap().preliminary.access, RootAccess::Unconfigured);
}
