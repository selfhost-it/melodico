use super::is_finished;

#[test]
fn short_books_stay_in_progress_until_the_end() {
    assert!(!is_finished(24_000, 0, true));
    assert!(!is_finished(24_000, 16_000, true));
    assert!(is_finished(24_000, 24_000, true));
    assert!(!is_finished(120_000, 119_999, true));
}

#[test]
fn long_books_can_restart_and_finish_inside_the_last_two_minutes() {
    assert!(!is_finished(300_000, 0, true));
    assert!(!is_finished(300_000, 180_000, true));
    assert!(is_finished(300_000, 180_001, true));
    assert!(!is_finished(300_000, 180_001, false));
    assert!(is_finished(300_000, 300_000, false));
}
