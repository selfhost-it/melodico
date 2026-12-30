use super::*;

#[tokio::test]
async fn permission_recheck_publishes_saved_lyrics_without_a_second_lookup() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    let (_, admin) = app.user("recheck", "admin").await;
    configure(&app, "automatic", "data").await;
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false,"plainLyrics":"Synthetic recovery"
        })),
    )
    .await;
    assert_eq!(request(&app, &client, "play").await["status"], "found");
    configure(&app, "automatic", "album").await;
    sqlx::query("UPDATE track_lyrics SET pending=1, issue='lyrics_pending' WHERE track_id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    let file = app.music_dir().join(AUDIO).with_extension("txt");
    for storage in ["data", "album"] {
        configure(&app, "automatic", storage).await;
        if storage == "album" {
            sqlx::query(
                "UPDATE track_lyrics SET pending=1, issue='lyrics_pending' WHERE track_id=1",
            )
            .execute(app.db.write())
            .await
            .unwrap();
        }
        let response = admin
            .post(app.url("/api/admin/library/access/music"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({"action":"recheck"}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(file.exists(), storage == "album");
        assert!(
            melodico_scanner::lyrics::issues(&app.db)
                .await
                .unwrap()
                .is_empty()
        );
    }
    assert_eq!(
        fs::read_to_string(file).unwrap().trim(),
        "Synthetic recovery"
    );
    app.stop().await;
}
