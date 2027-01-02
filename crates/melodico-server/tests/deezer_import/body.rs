use super::*;

/// The body of an import in `replace` mode with the cover, with the matches of step 3 as they come.
pub(super) async fn import_body(app: &TestApp, client: &reqwest::Client, id: i64) -> Value {
    edition_body(app, client, id, 2).await
}

pub(super) async fn edition_body(
    app: &TestApp,
    client: &reqwest::Client,
    id: i64,
    edition: u64,
) -> Value {
    let (status, matched) = post(
        app,
        client,
        &format!("/api/albums/{id}/deezer/match"),
        &json!({"deezer_album_id": edition}),
    )
    .await;
    assert_eq!(status, 200, "{matched}");
    let mapping: Vec<Value> = matched["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| json!({"track_id": f["track_id"], "deezer_track_id": f["deezer_track_id"]}))
        .collect();
    assert!(matched["revision"].is_string());
    json!({"deezer_album_id": edition, "revision": matched["revision"], "mode": "replace", "use_cover": true, "mapping": mapping})
}
