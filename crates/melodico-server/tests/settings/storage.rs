use super::{Launch, TestApp, defaults, get, json, put};

#[tokio::test]
async fn each_storage_category_round_trips_independently_of_lookup_and_the_other_library() {
    let app = TestApp::launch(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("ada", "admin").await;
    for bits in 0..128 {
        let dest = |mask| if bits & mask == 0 { "data" } else { "album" };
        let choices = json!({
            "music": {
                "metadata":dest(1), "covers":dest(2), "lyrics":dest(4),
                "artist_metadata":dest(32), "artist_photos":dest(64)
            },
            "audiobooks": {"metadata":dest(8), "covers":dest(16)}
        });
        let saved = put(&app, &admin, &json!({"storage":choices})).await;
        assert_eq!(saved.status(), 200);
        assert_eq!(
            saved.json::<serde_json::Value>().await.unwrap()["storage"],
            choices
        );
        let fresh = get(&app, &admin).await;
        assert_eq!(fresh["storage"], choices);
        assert_eq!(fresh["lyrics"], defaults()["lyrics"]);
    }
    let mut events = app.events.subscribe();
    let mode = json!({"lyrics":{"mode":"off"}});
    assert_eq!(put(&app, &admin, &mode).await.status(), 200);
    assert_eq!(
        get(&app, &admin).await["storage"]["music"]["lyrics"],
        "album"
    );
    assert_eq!(
        &*events.recv().await.unwrap().data,
        r#"{"sections":["lyrics"]}"#
    );

    let one = json!({"storage":{"music":{"covers":"data"}}});
    assert_eq!(put(&app, &admin, &one).await.status(), 200);
    let event = events.recv().await.unwrap();
    assert_eq!(event.name, "settings.changed");
    assert_eq!(&*event.data, r#"{"sections":["storage"]}"#);
    let fresh = get(&app, &admin).await;
    assert_eq!(fresh["lyrics"], mode["lyrics"]);
    assert_eq!(
        fresh["storage"],
        json!({
            "music":{
                "metadata":"album", "covers":"data", "lyrics":"album",
                "artist_metadata":"album", "artist_photos":"album"
            },
            "audiobooks":{"metadata":"album", "covers":"album"}
        })
    );

    let both = json!({"lyrics":{"mode":"on_demand"},"storage":{"music":{"lyrics":"data"}}});
    assert_eq!(put(&app, &admin, &both).await.status(), 200);
    assert_eq!(
        &*events.recv().await.unwrap().data,
        r#"{"sections":["lyrics","storage"]}"#
    );
    let fresh = get(&app, &admin).await;
    assert_eq!(fresh["lyrics"], both["lyrics"]);
    assert_eq!(
        fresh["storage"]["music"],
        json!({
            "metadata":"album", "covers":"data", "lyrics":"data",
            "artist_metadata":"album", "artist_photos":"album"
        })
    );
    app.stop().await;
}

#[tokio::test]
async fn invalid_storage_cannot_partially_save_or_change_an_unconfigured_library() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let (_, listener) = app.user("ella", "listener").await;
    let mut events = app.events.subscribe();
    let change = json!({"storage":{"music":{"lyrics":"album"}}});
    assert_eq!(put(&app, &listener, &change).await.status(), 403);
    for invalid in [
        json!(null),
        json!({}),
        json!({"other":{"metadata":"data"}}),
        json!({"music":null}),
        json!({"music":{}}),
        json!({"music":{"covers":null}}),
        json!({"music":{"artist_metadata":null}}),
        json!({"music":{"artist_metadata":"album","artist_photos":"external"}}),
        json!({"audiobooks":{"artist_metadata":"album"}}),
        json!({"music":{"metadata":"album","lyrics":"external"}}),
        json!({"music":{"unknown":"data"}}),
        json!({"music":{"lyrics":"album"},"audiobooks":{"metadata":"album"}}),
        json!({"audiobooks":{"lyrics":"data"}}),
    ] {
        let body = json!({"storage":invalid, "lyrics":{"mode":"off"}, "deezer":{"enabled":false}});
        assert_eq!(put(&app, &admin, &body).await.status(), 422, "{body}");
    }
    assert!(matches!(
        events.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));
    assert_eq!(get(&app, &admin).await, defaults());

    // A configured folder may later be hidden. Saving another library preserves its choices.
    melodico_core::settings::save(
        &app.db,
        &[("storage.audiobooks.covers", r#""album""#.into())],
    )
    .await
    .unwrap();
    assert_eq!(put(&app, &admin, &change).await.status(), 200);
    let fresh = get(&app, &admin).await;
    assert_eq!(fresh["storage"]["audiobooks"]["covers"], "album");
    assert_eq!(
        fresh["storage"]["music"],
        json!({
            "metadata":"data","covers":"data","lyrics":"album",
            "artist_metadata":"data","artist_photos":"data"
        })
    );
    app.stop().await;
}

#[tokio::test]
async fn noncanonical_settings_shapes_cannot_enable_lookups_or_album_writes() {
    let app = TestApp::launch(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("ada", "admin").await;
    let mut events = app.events.subscribe();
    for invalid in [
        json!({"storage":{"music":{"lyrics":{"album":null}}}}),
        json!({"storage":{"music":["album","album","data"]}}),
        json!({"storage":{"audiobooks":["album","album"]}}),
        json!({"storage":[{"lyrics":"album"},{"covers":"album"}]}),
        json!({"lyrics":{"mode":{"automatic":null}}}),
        json!({"lyrics":["off"]}),
    ] {
        let mut body = invalid;
        body["deezer"] = json!({"enabled":false});
        let response = put(&app, &admin, &body).await;
        assert_eq!(response.status(), 422, "{body}");
    }
    let array = json!([null,null,{"enabled":false},null,{"mode":"off"},{"music":{"lyrics":"album"}},null,null]);
    assert_eq!(put(&app, &admin, &array).await.status(), 422);
    assert!(matches!(
        events.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));
    assert_eq!(get(&app, &admin).await, defaults());
    app.stop().await;
}

#[tokio::test]
async fn invalid_sibling_sections_cannot_commit_storage_but_null_siblings_stay_unchanged() {
    let app = TestApp::start().await;
    let (_, admin) = app.user("ada", "admin").await;
    let mut events = app.events.subscribe();
    let storage = json!({"music":{"lyrics":"album"}});
    for mut body in [
        json!({"deezer":[false]}),
        json!({"openlibrary":[false]}),
        json!({"backup":["03:30",4]}),
        json!({"library":["04:00",false,7]}),
        json!({"radio":["monday","10:30"]}),
        json!({"radio":{"weekday":{"monday":null},"time":"10:30"}}),
        json!({"ai":[4,3,2,1]}),
    ] {
        body["storage"] = storage.clone();
        let response = put(&app, &admin, &body).await;
        assert_eq!(response.status(), 422, "{body}");
        assert_eq!(get(&app, &admin).await, defaults());
    }
    assert!(matches!(
        events.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));

    let change = json!({
        "library":null, "backup":null, "deezer":null, "openlibrary":null,
        "radio":null, "ai":null, "storage":storage
    });
    let mut expected = defaults();
    expected["storage"]["music"]["lyrics"] = json!("album");
    assert_eq!(put(&app, &admin, &change).await.status(), 200);
    assert_eq!(get(&app, &admin).await, expected);
    assert_eq!(
        &*events.recv().await.unwrap().data,
        r#"{"sections":["storage"]}"#
    );
    app.stop().await;
}

#[tokio::test]
async fn artist_storage_is_opt_in_and_preview_requires_music_access() {
    use crate::common::http::send_json;
    use reqwest::Method;

    let app = TestApp::start().await;
    let (id, admin) = app.user("ada", "admin").await;
    let old = json!({"storage":{"music":{"metadata":"album","covers":"album"}}});
    assert_eq!(put(&app, &admin, &old).await.status(), 200);
    let music = &get(&app, &admin).await["storage"]["music"];
    assert_eq!(music["artist_metadata"], "data");
    assert_eq!(music["artist_photos"], "data");

    let choices = json!({"music":{"artist_metadata":"album","artist_photos":"album"}});
    let preview = || {
        send_json(
            &app,
            &admin,
            Method::POST,
            "/api/admin/library/transfer/preview",
            Some(choices.clone()),
        )
    };
    let (status, estimates) = preview().await;
    assert_eq!(status, 200);
    assert_eq!(estimates[0]["category"], "artist_metadata");
    assert_eq!(estimates[1]["category"], "artist_photos");
    let profiles = json!({"storage":{"music":{"artist_metadata":"album"}}});
    assert_eq!(put(&app, &admin, &profiles).await.status(), 200);
    assert_eq!(preview().await.1, json!([estimates[1]]));
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(preview().await.0, 403);
    let photos = json!({"storage":{"music":{"artist_photos":"album"}}});
    assert_eq!(put(&app, &admin, &photos).await.status(), 403);
    assert_eq!(
        get(&app, &admin).await["storage"]["music"]["artist_photos"],
        "data"
    );
    app.stop().await;
}
