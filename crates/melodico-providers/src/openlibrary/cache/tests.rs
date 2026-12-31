use super::*;

#[test]
fn reuses_live_request_locks_and_removes_dead_entries() {
    let mut cache = Cache::default();
    let first = Url::parse("https://example.org/search.json?q=first").unwrap();
    let second = Url::parse("https://example.org/search.json?q=second").unwrap();

    let lock = cache.request_lock(&first);
    assert!(Arc::ptr_eq(&lock, &cache.request_lock(&first)));
    drop(lock);

    let _other = cache.request_lock(&second);
    assert_eq!(cache.pending.len(), 1);
    assert!(cache.pending.contains_key(&second));
}

#[tokio::test(start_paused = true)]
async fn evicts_oldest_and_expires() {
    let mut cache = Cache::default();
    let url = |i| Url::parse(&format!("https://example.org/?q={i}")).unwrap();
    for i in 0..65 {
        cache.insert(
            url(i),
            Answer {
                body: i.into(),
                path: String::new(),
                outcome: Outcome::Invalid,
            },
        );
    }
    assert!(cache.get(&url(0)).is_none());
    assert_eq!(cache.get(&url(1)).unwrap().body, 1);
    tokio::time::advance(TTL).await;
    assert!(cache.get(&url(64)).is_none());
}
