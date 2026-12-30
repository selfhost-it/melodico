use super::{
    AUDIO, Mock, MockServer, Request, add, configure, end, fs, json, query_param, setup_batch,
    start, summary, text,
};

#[tokio::test]
async fn physical_replacements_before_and_during_lookup_are_skipped_without_a_scan() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    configure(&app, "automatic", "album").await;
    add(&app, 5).await;
    let plan = summary(&app, &admin).await;
    assert_eq!(plan["counts"]["todo"], 2);
    let path = app.music_dir().join(AUDIO);
    let next = path.with_file_name("5.flac");
    fs::write(&next, "different recording").unwrap();
    let target = path.clone();
    Mock::given(query_param("track_name", "Test"))
        .respond_with(move |_: &Request| {
            let other = target.with_extension("tmp");
            // Keep the size and modification time to exercise descriptor identity.
            fs::write(&other, "different").unwrap();
            let original = fs::metadata(&target).unwrap();
            assert_eq!(original.len(), fs::metadata(&other).unwrap().len());
            fs::File::open(&other)
                .unwrap()
                .set_modified(original.modified().unwrap())
                .unwrap();
            fs::rename(&other, &target).unwrap();
            text()
        })
        .expect(1)
        .mount(&server)
        .await;
    let (code, response) = start(
        &app,
        &admin,
        json!({"confirm":true,"revision":plan["revision"]}),
    )
    .await;
    assert_eq!(code, 202);
    let job = end(&app, &admin, response["job_id"].as_i64().unwrap(), "done").await;
    assert_eq!(job["counters"]["skipped"], 2);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    assert!(!path.with_extension("txt").exists());
    assert!(!next.with_extension("txt").exists());
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM track_lyrics")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(saved, 0);
    // The resized recording cannot enter a fresh queue with the old index.
    assert_eq!(summary(&app, &admin).await["counts"]["unavailable"], 1);
    app.stop().await;
}
