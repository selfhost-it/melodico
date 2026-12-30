//! REST and Subsonic must both use the same materialized values during a conflict.
mod common;

use common::{
    TestApp,
    http::send_json,
    subsonic::{app_of, call},
};
use melodico_scanner::{
    fingerprint::fingerprint,
    portable::{current, project, save},
    scan,
};
use reqwest::Method;
use serde_json::{Value, json};
use std::fs;
use synthlib::format::{self, Tone};

async fn both(app: &TestApp, client: &reqwest::Client, params: &str, year: i64, genre: &str) {
    let web: Value = client
        .get(app.url("/api/albums/1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let sub = call(app, "getAlbum", &format!("{params}&id=al-1")).await;
    let album = &sub["album"];
    assert_eq!(web["year"], year, "{web}");
    assert_eq!(album["year"], year, "{album}");
    assert_eq!(album["name"], "Offline");
    assert_eq!(web["title"], album["name"]);
    assert_eq!(web["artist"], "Ensemble");
    assert_eq!(web["artist"], album["artist"]);
    assert_eq!(web["genres"][0]["name"], genre);
    assert_eq!(album["genre"], genre);
    let song = &web["discs"][0]["tracks"][0];
    assert_eq!(song["title"], "Arrival");
    assert_eq!(song["title"], album["song"][0]["title"]);
    assert_eq!(song["guests"][0]["name"], "Soloist");
    assert!(web.get("conflicts").is_none());
    assert!(album.get("conflicts").is_none());
}

#[tokio::test]
async fn album_values_survive_conflicts_until_the_selected_version_is_committed() {
    let app = TestApp::start().await;
    let (user, client) = app.user("listener", "user").await;
    let (_, params) = app_of(&app, "device", "user").await;
    let (_, admin) = app.user("ada", "admin").await;
    let music = app.music_dir();
    let root = music.join("Record");
    fs::create_dir_all(&root).unwrap();
    let track = root.join("01.flac");
    format::encode(
        format::by_name("flac-16-44").unwrap(),
        Tone {
            frequency: 444,
            seconds: 2,
        },
        &track,
    )
    .unwrap();
    let print = fingerprint(&track).unwrap();
    let mut doc = json!({"format":"melodico","schemaVersion":1,"type":"album",
        "album":{"title":{"value":"Offline","source":"manual"},"artists":{"value":["Ensemble"],"source":"manual"},
              "year":{"value":1976,"source":"tags"},"genres":{"value":["Jazz"],"source":"deezer"}},
        "tracks":[{"path":"01.flac","fingerprint":print,"title":{"value":"Arrival","source":"manual"},
             "artists":{"value":["Player"],"source":"manual"},"guests":{"value":["Soloist"],"source":"manual"}}]});
    let path = root.join("melodico.json");
    fs::write(&path, doc.to_string()).unwrap();
    scan(&app.db, &app.events, &music).await.unwrap();
    both(&app, &client, &params, 1976, "Jazz").await;
    common::library::rate(&app.db, user, "album", 1, 5).await;
    sqlx::query("INSERT INTO playlists(owner_id,name) VALUES(?,'Private')")
        .bind(user)
        .execute(app.db.write())
        .await
        .unwrap();
    for target in ["album", "data"] {
        let update = json!({"storage":{"music":{"metadata": target}}});
        assert_eq!(
            send_json(
                &app,
                &admin,
                Method::PUT,
                "/api/admin/settings",
                Some(update)
            )
            .await
            .0,
            200
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), doc.to_string());
    }
    let mut tx = app.db.begin_write().await.unwrap();
    let mut state = current(&mut tx, 1).await.unwrap();
    let local = json!({"value":1977,"source":"manual"});
    state.local["album"]["year"] = local.clone();
    state.visible["album"]["year"] = local;
    project(&mut tx, 1, &state).await.unwrap();
    save(&mut tx, 1, &state).await.unwrap();
    tx.commit().await.unwrap();
    both(&app, &client, &params, 1977, "Jazz").await;
    doc["album"]["year"]["value"] = json!(1978);
    doc["album"]["genres"]["value"] = json!(["Pop"]);
    fs::write(&path, doc.to_string()).unwrap();
    scan(&app.db, &app.events, &music).await.unwrap();
    both(&app, &client, &params, 1977, "Pop").await;
    let url = "/api/admin/library/albums/1/comparison";
    assert_eq!(
        send_json(&app, &client, Method::GET, url, None).await.0,
        403
    );
    let (status, comparison) = send_json(&app, &admin, Method::GET, url, None).await;
    assert_eq!(status, 200);
    assert_eq!(comparison["destination"], "data");
    assert_eq!(
        comparison["differences"],
        json!([{"pointer":"/album/year", "database":1977, "file":1978}])
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), doc.to_string());
    let choice = json!({"revision":comparison["revision"],"action":"file"});
    assert_eq!(
        send_json(&app, &client, Method::POST, url, Some(choice.clone()))
            .await
            .0,
        403
    );
    let (a, b) = tokio::join!(
        send_json(&app, &admin, Method::POST, url, Some(choice.clone())),
        send_json(&app, &admin, Method::POST, url, Some(choice)),
    );
    assert!(matches!((a.0, b.0), (204, 409) | (409, 204)), "{a:?} {b:?}");
    assert_eq!(sqlx::query_scalar::<_,i64>(
        "SELECT rating FROM ratings r JOIN playlists p ON p.owner_id=r.user_id WHERE r.kind='album'
            AND r.ref_id=1 AND r.user_id=? AND p.name='Private'"
    ).bind(user).fetch_one(app.db.read()).await.unwrap(),5);
    scan(&app.db, &app.events, &music).await.unwrap();
    both(&app, &client, &params, 1978, "Pop").await;
    assert_eq!(fs::read_to_string(path).unwrap(), doc.to_string());
    app.stop().await;
}
