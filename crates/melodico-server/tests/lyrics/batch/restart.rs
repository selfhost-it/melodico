use super::{
    AUDIO, Duration, MockServer, ResponseTemplate, Value, begin, end, expect_one, fs, setup_batch,
    wait,
};

#[tokio::test]
async fn restarting_restores_the_delay_before_playback_and_preview_even_without_resume() {
    let server = MockServer::start().await;
    let (app, admin) = setup_batch(&server).await;
    expect_one(
        &server,
        ResponseTemplate::new(429).insert_header("Retry-After", "90"),
    )
    .await;
    let id = begin(&app, &admin).await;
    wait(&app, &admin, |j| {
        j["counters"]["retry_at"].as_i64().unwrap_or(0) > 0
    })
    .await;
    app.jobs.stop(Duration::from_secs(2)).await;
    end(&app, &admin, id, "failed").await;

    // Launch a new HTTP router and a new client over the same database.
    let mut state = app.state.clone();
    let url = format!("{}/api/get", server.uri()).parse().unwrap();
    let client = melodico_providers::lrclib::Lrclib::at(url).unwrap();
    state.lyrics = melodico_server::LyricsService::new(
        &app.db,
        Some(app.music_dir()),
        None,
        std::sync::Arc::new(client),
    )
    .await
    .unwrap();
    state.jobs =
        melodico_core::jobs::Jobs::new(app.db.clone(), app.events.clone(), [state.lyrics.job()])
            .await
            .unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!(
        "http://{}/api/tracks/1/lyrics",
        socket.local_addr().unwrap()
    );
    let serving = tokio::spawn(async move {
        axum::serve(
            socket,
            melodico_server::app(state)
                .into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    let play = admin
        .post(format!("{base}?trigger=play"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(play.status(), 200);
    assert_eq!(play.json::<Value>().await.unwrap()["status"], "unavailable");
    fs::write(app.music_dir().join(AUDIO).with_extension("txt"), "local").unwrap();
    let preview = admin
        .post(format!("{base}/preview"))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    assert_eq!(preview.status(), 503);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    serving.abort();
    app.stop().await;
}
