//! Decisions are scoped to one unchanged, reviewable snapshot of one album.
mod common;
#[path = "recording_review/edges.rs"]
mod edges;
use common::{
    TestApp,
    http::{send, send_json},
};
use melodico_core::{
    collection,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use melodico_scanner::{portable, scan};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use std::fs;
use synthlib::{
    catalog::Tags,
    format::{self, Tone},
    tags,
};

const URL: &str = "/api/admin/library/albums/1/recordings";
const ISSUES: &str = "/api/admin/library/issues";

async fn scan_music(app: &TestApp) {
    scan(&app.db, &app.events, &app.music_dir()).await.unwrap();
}

async fn read(app: &TestApp) -> portable::State {
    portable::load(&mut app.db.read().acquire().await.unwrap(), 1)
        .await
        .unwrap()
        .unwrap()
}

async fn setup() -> (TestApp, Client) {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir().join("Record");
    fs::create_dir_all(&root).unwrap();
    for n in 1..=4 {
        let path = root.join(format!("{n}.flac"));
        format::encode(
            format::by_name("flac-16-44").unwrap(),
            Tone {
                frequency: 300 + n * 31,
                seconds: 1,
            },
            &path,
        )
        .unwrap();
        tags::write(
            &path,
            &Tags {
                title: Some(format!("Song {n}")),
                artist: Some(if n == 3 { "Band, Singer" } else { "Band" }.into()),
                album: Some("Record".into()),
                track: Some(n),
                ..Default::default()
            },
            None,
        )
        .unwrap();
    }
    scan_music(&app).await;
    let mut doc = portable::catalog(&mut app.db.read().acquire().await.unwrap(), 1)
        .await
        .unwrap()
        .tags;
    for (i, t) in doc["tracks"].as_array_mut().unwrap().iter_mut().enumerate() {
        t["fingerprint"] = json!(format!("8888:{i:032x}"));
        t["year"] = json!({"source":"manual","value":1998});
        match i {
            0 | 1 => t["disc"] = json!({"source":"deezer","value":2}),
            2 => t["artists"] = json!({"source":"deezer","value":["Band"]}),
            _ => t["title"] = json!({"source":"manual","value":"Studio version"}),
        }
    }
    fs::write(
        root.join("melodico.json"),
        collection::encode_album(&doc).unwrap(),
    )
    .unwrap();
    scan_music(&app).await;
    (app, admin)
}

async fn review(app: &TestApp, admin: &Client) -> Value {
    let response = send(app, admin, Method::GET, URL, None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let data: Value = response.json().await.unwrap();
    assert!(!data.to_string().contains(app.music_dir().to_str().unwrap()));
    data
}

fn decide(view: &Value, selections: &[(usize, bool)]) -> Value {
    let decisions: Vec<_> = selections
        .iter()
        .map(|(i, same)| json!({"track_id":view["rows"][*i]["track_id"],"same":same}))
        .collect();
    json!({"revision":view["revision"],"decisions":decisions})
}

async fn apply(app: &TestApp, admin: &Client, body: Value) -> u16 {
    send_json(app, admin, Method::POST, URL, Some(body)).await.0
}

#[tokio::test]
async fn same_and_different_are_durable_and_an_exclusion_can_be_reviewed_later() {
    let (app, admin) = setup().await;
    let path = app.music_dir().join("Record/melodico.json");
    let original = fs::read(&path).unwrap();
    let before = read(&app).await;
    let view = review(&app, &admin).await;
    assert_eq!(before, read(&app).await);
    assert_eq!(view["destination"], "data");
    let rows = &view["rows"];
    assert_eq!(rows.as_array().unwrap().len(), 4);
    assert_eq!(rows[0]["group"], "position");
    assert_eq!(rows[0]["saved"]["disc"], 2);
    assert!(rows[0]["current"]["disc"].is_null());
    assert_eq!(rows[1]["group"], "position");
    assert_eq!(rows[2]["group"], "guests", "{rows}");
    assert!(rows[3]["group"].is_null());
    assert_eq!(rows[3]["reasons"], json!(["title"]));
    let issue = &send_json(&app, &admin, Method::GET, ISSUES, None).await.1["items"][0];
    assert_eq!(issue["tracks"], 4);
    let ignore = format!("{ISSUES}/{}", issue["id"]);
    assert_eq!(
        send_json(
            &app,
            &admin,
            Method::POST,
            &ignore,
            Some(json!({"action":"ignore"}))
        )
        .await
        .0,
        204
    );
    let first = decide(&view, &[(0, true), (3, false)]);
    assert_eq!(apply(&app, &admin, first.clone()).await, 204);
    assert_eq!(apply(&app, &admin, first).await, 409);
    scan_music(&app).await;
    let changed = send_json(&app, &admin, Method::GET, ISSUES, None).await.1;
    assert_eq!(changed["open"], 1);
    assert_eq!(changed["ignored"], 0);
    assert_eq!(changed["items"][0]["tracks"], 2);
    assert_ne!(changed["items"][0]["id"], issue["id"]);
    let second = review(&app, &admin).await;
    assert_eq!(second["rows"][0]["track_id"], rows[1]["track_id"]);
    assert_eq!(
        apply(&app, &admin, decide(&second, &[(0, true), (1, true)])).await,
        204
    );
    scan_music(&app).await;
    let final_state = read(&app).await;
    assert_eq!(final_state.issue, None);
    assert_eq!(final_state.bindings, vec![Some(0), Some(1), Some(2), None]);
    assert_eq!(final_state.visible["tracks"][0]["year"]["value"], 1998);
    assert_eq!(
        final_state.visible["tracks"][2]["artists"]["value"][0],
        "Band"
    );
    assert_eq!(final_state.visible["tracks"][3]["title"]["value"], "Song 4");
    assert!(final_state.visible["tracks"][3]["year"].is_null());
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(
        send(&app, &admin, Method::GET, URL, None).await.status(),
        409
    );
    app.stop().await;
}

#[tokio::test]
async fn destination_change_invalidates_review_and_publication_waits_for_every_choice() {
    let (app, admin) = setup().await;
    let path = app.music_dir().join("Record/melodico.json");
    let original = fs::read(&path).unwrap();
    let view = review(&app, &admin).await;
    settings::save(
        &app.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    assert_eq!(apply(&app, &admin, decide(&view, &[(0, true)])).await, 409);
    let view = review(&app, &admin).await;
    assert_eq!(
        apply(&app, &admin, decide(&view, &[(0, true), (1, true)])).await,
        204
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    let choices = decide(&review(&app, &admin).await, &[(0, true), (1, false)]);
    let (a, b) = tokio::join!(
        apply(&app, &admin, choices.clone()),
        apply(&app, &admin, choices)
    );
    assert!(matches!((a, b), (204, 409) | (409, 204)));
    let updated = fs::read(&path).unwrap();
    assert_ne!(updated, original);
    let doc = collection::read_album(&updated).unwrap();
    let s = read(&app).await;
    assert_eq!(
        doc["tracks"][0]["fingerprint"],
        s.tags["tracks"][0]["fingerprint"]
    );
    assert_eq!(doc["tracks"][0]["year"]["source"], "manual");
    assert_eq!(doc["tracks"][0]["disc"]["source"], "deezer");
    assert_eq!(doc["tracks"][3]["title"]["value"], "Song 4");
    assert!(doc["tracks"][3]["year"].is_null());
    assert!(doc.get("different").is_none());
    scan_music(&app).await;
    let after = read(&app).await;
    assert!(after.issue.is_none());
    let rejected =
        &serde_json::to_value(&after).unwrap()["different"][after.ids[3].to_string()]["document"];
    assert_eq!(rejected["title"]["value"], "Studio version");
    assert_eq!(rejected["year"]["value"], 1998);
    assert_eq!(fs::read(path).unwrap(), updated);
    app.stop().await;
}

#[tokio::test]
async fn restricted_users_stale_inputs_and_duplicate_choices_cannot_edit_the_album() {
    let (app, admin) = setup().await;
    let (id, restricted) = app.user("nia", "admin").await;
    let (_, user) = app.user("kai", "user").await;
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let before = read(&app).await;
    let view = review(&app, &admin).await;
    let body = decide(&view, &[(0, true)]);
    for client in [&restricted, &user] {
        assert_eq!(
            send(&app, client, Method::GET, URL, None).await.status(),
            403
        );
        assert_eq!(apply(&app, client, body.clone()).await, 403);
    }
    assert_eq!(apply(&app, &admin, decide(&view, &[])).await, 409);
    assert_eq!(
        apply(&app, &admin, decide(&view, &[(0, true), (0, false)])).await,
        409
    );
    let mut foreign = decide(&view, &[(0, true), (1, true)]);
    foreign["decisions"][1]["track_id"] = json!(1000);
    assert_eq!(apply(&app, &admin, foreign).await, 409);
    let folder = app.music_dir().join("Record");
    let path = folder.join("melodico.json");
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, [bytes.as_slice(), b" "].concat()).unwrap();
    assert_eq!(apply(&app, &admin, body.clone()).await, 409);
    fs::write(path, bytes).unwrap();
    fs::write(folder.join("1.flac"), b"replacement").unwrap();
    assert_eq!(apply(&app, &admin, body).await, 409);
    assert_eq!(before, read(&app).await);
    app.stop().await;
}

#[tokio::test]
async fn local_corrections_with_no_album_document_can_be_recovered() {
    recover_local(false).await;
}

#[tokio::test]
async fn local_corrections_with_a_partial_document_can_be_recovered() {
    recover_local(true).await;
}

async fn recover_local(partial: bool) {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let root = app.music_dir().join("Record");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("one.flac");
    let write = |frequency, album: &str, number| {
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        format::encode(
            format::by_name("flac-16-44").unwrap(),
            Tone {
                frequency,
                seconds: 1,
            },
            &path,
        )
        .unwrap();
        tags::write(
            &path,
            &Tags {
                title: Some("Original".into()),
                artist: Some("Band".into()),
                album: Some(album.into()),
                track: number,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    };
    write(300, "Before", Some(1));
    let sidecar = root.join("melodico.json");
    if partial {
        let doc = json!({"format":"melodico","schemaVersion":2,"type":"album",
            "album":{"title":{"value":"Other","source":"manual"}}});
        fs::write(&sidecar, collection::encode_album(&doc).unwrap()).unwrap();
    }
    scan_music(&app).await;
    let mut tx = app.db.begin_write().await.unwrap();
    let mut s = portable::current(&mut tx, 1).await.unwrap();
    let year = json!({"source":"manual","value":2001});
    s.visible["tracks"][0]["year"] = year.clone();
    s.local["tracks"][0]["year"] = year.clone();
    portable::project(&mut tx, 1, &s).await.unwrap();
    portable::save(&mut tx, 1, &s).await.unwrap();
    tx.commit().await.unwrap();
    write(511, "After", None);
    scan_music(&app).await;
    let before = read(&app).await;
    assert!(before.visible["tracks"][0]["year"].is_null());
    let view = review(&app, &admin).await;
    assert_eq!(view["rows"][0]["saved"]["title"], "Original");
    let row = &view["rows"][0];
    assert_eq!(row["saved"]["album"], "Before");
    assert_eq!(row["current"]["album"], "After");
    assert_eq!(row["reasons"], json!(["album", "number"]));
    assert!(row["group"].is_null());
    assert_eq!(apply(&app, &admin, decide(&view, &[(0, true)])).await, 204);
    scan_music(&app).await;
    let after = read(&app).await;
    assert!(after.issue.is_none());
    assert_eq!(after.visible["tracks"][0]["year"], year);
    assert!(after.visible["tracks"][0]["number"].is_null());
    assert_eq!(sidecar.exists(), partial);
    app.stop().await;
}
