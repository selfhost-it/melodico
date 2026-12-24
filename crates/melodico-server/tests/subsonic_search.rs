//! `search2` and `search3` on `/rest`: counts, offsets, and the empty query that pages
//! through the whole library.

mod common;

use std::collections::BTreeSet;

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};

/// The artists, albums and songs that `method` finds with `query`.
async fn found(app: &TestApp, params: &str, method: &str, query: &str) -> [Vec<String>; 3] {
    let answer = call(app, method, &format!("{params}&{query}")).await;
    assert_eq!(answer["status"], "ok", "{query}: {answer}");
    let key = if method == "search3" {
        "searchResult3"
    } else {
        "searchResult2"
    };
    let result = &answer[key];
    ["artist", "album", "song"].map(|kind| {
        if result[kind].is_null() {
            Vec::new()
        } else {
            ids(&result[kind])
        }
    })
}

#[tokio::test]
async fn a_search_finds_artists_albums_and_songs_page_by_page() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    let everything = [
        vec!["ar-1", "ar-2", "ar-3"],
        vec!["al-1", "al-2"],
        vec!["tr-1", "tr-2", "tr-3"],
    ];
    for query in ["query=", "query=%22%22", "query=%20", ""] {
        assert_eq!(
            found(&app, &params, "search3", query).await,
            everything,
            "{query}"
        );
    }
    assert_eq!(
        found(
            &app,
            &params,
            "search3",
            "query=&artistCount=1&artistOffset=1&albumCount=0&songOffset=2"
        )
        .await,
        [vec!["ar-2"], vec![], vec!["tr-3"]]
    );
    assert_eq!(
        found(&app, &params, "search3", "query=blue").await,
        [vec![], vec!["al-1", "al-2"], vec!["tr-2"]]
    );
    assert_eq!(
        found(&app, &params, "search3", "query=Coltrane").await,
        [vec!["ar-3"], vec![], vec![]],
        "a guest is found"
    );
    assert_eq!(
        found(&app, &params, "search3", "query=lost").await,
        [Vec::<&str>::new(), vec![], vec![]],
        "a missing song"
    );

    let folders = call(&app, "search2", &format!("{params}&query=kind")).await;
    let album = &folders["searchResult2"]["album"][0];
    assert_eq!(
        (album["id"].as_str(), album["isDir"].as_bool()),
        (Some("al-1"), Some(true))
    );
    let invalid = call(&app, "search3", &format!("{params}&query=&songCount=molti")).await;
    assert_eq!(invalid["error"]["code"], 0);
    app.stop().await;
}

#[tokio::test]
async fn the_empty_query_pages_through_the_whole_edge_library() {
    let app = TestApp::start().await;
    synthlib::edge::build(&app.music_dir()).unwrap();
    melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
        .await
        .unwrap();
    let (_, params) = app_of(&app, "giulia", "user").await;
    for (kind, table) in [
        (
            "song",
            "SELECT count(*) FROM tracks WHERE missing_since IS NULL",
        ),
        ("album", "SELECT count(*) FROM albums WHERE track_count > 0"),
        (
            "artist",
            "SELECT count(*) FROM artists WHERE album_count + track_count + featured_count > 0",
        ),
    ] {
        let expected: i64 = sqlx::query_scalar(table)
            .fetch_one(app.db.read())
            .await
            .unwrap();
        let mut seen = Vec::new();
        loop {
            let counts = ["artist", "album", "song"]
                .map(|k| format!("{k}Count={}", if k == kind { 7 } else { 0 }));
            let query = format!("query=&{}&{kind}Offset={}", counts.join("&"), seen.len());
            let answer = call(&app, "search3", &format!("{params}&{query}")).await;
            let page = &answer["searchResult3"][kind];
            if page.as_array().is_none_or(Vec::is_empty) {
                break;
            }
            seen.extend(ids(page));
        }
        let distinct: BTreeSet<&String> = seen.iter().collect();
        assert_eq!(distinct.len(), seen.len(), "{kind}: no item twice");
        assert_eq!(
            i64::try_from(seen.len()).unwrap(),
            expected,
            "{kind}: no item left out"
        );
    }
    app.stop().await;
}

/// Check the bytes on the wire against the general-purpose renderer, including
/// the order of the XML siblings and attributes and the fields of the envelope.
async fn body(app: &TestApp, method: &str, params: &str, format: &str) -> String {
    let path = format!("/rest/{method}?{params}&f={format}");
    let response = app.get(&path).await;
    assert_eq!(response.status(), 200);
    let media = match format {
        "json" => "application/json",
        _ => "text/xml; charset=utf-8",
    };
    assert_eq!(response.headers()["content-type"], media);
    response.text().await.unwrap()
}

#[tokio::test]
async fn search_keeps_empty_arrays_escaping_and_open_subsonic_fields() {
    use melodico_server::subsonic::response::{Format, object, render};
    use serde_json::{Value, json};

    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (user, params) = app_of(&app, "giulia", "user").await;
    library::rate(&app.db, user, "track", 1, 5).await;
    let title = "À & <雪> \"live\" \\ '61";
    sqlx::query("UPDATE tracks SET title = ? WHERE id = 1")
        .bind(title)
        .execute(app.db.write())
        .await
        .unwrap();
    let detail = call(&app, "getSong", &format!("{params}&id=tr-1")).await;
    for (method, key) in [("search2", "searchResult2"), ("search3", "searchResult3")] {
        for query in [
            "query=",
            "query=absent",
            "query=&artistCount=0&albumCount=0",
        ] {
            let params = format!("{params}&{query}");
            let json = body(&app, method, &params, "json").await;
            let response: Value = serde_json::from_str(&json).unwrap();
            let result = &response["subsonic-response"][key];
            if query == "query=absent" {
                assert_eq!(result, &json!({"artist": [], "album": [], "song": []}));
            } else {
                let songs = &result["song"];
                assert_eq!(ids(songs), ["tr-1", "tr-2", "tr-3"]);
                assert_eq!(songs[0], detail["song"]);
                assert_eq!(songs[0]["title"], title);
                assert_eq!(songs[0]["userRating"], 5);
                assert_eq!(songs[0]["bitDepth"], 24);
                assert_eq!(ids(&songs[0]["albumArtists"]), ["ar-1"]);
                assert_eq!(ids(&songs[0]["artists"]), ["ar-1", "ar-3"]);
                assert_eq!(songs[2]["genres"], json!([{"name":"Soul"},{"name":"Jazz"}]));
                assert!(songs[2].get("bitDepth").is_none());
                if query == "query=" {
                    assert_eq!(ids(&result["artist"]), ["ar-1", "ar-2", "ar-3"]);
                    assert_eq!(ids(&result["album"]), ["al-1", "al-2"]);
                } else {
                    assert_eq!(result["artist"], json!([]));
                    assert_eq!(result["album"], json!([]));
                }
            }
            let payload = || Ok(object([(key, result.clone())]));
            assert_eq!(json, render(payload(), Format::Json));
            let xml = body(&app, method, &params, "xml").await;
            assert_eq!(xml, render(payload(), Format::Xml));
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn a_failure_reading_song_credits_discards_the_earlier_results() {
    use melodico_server::subsonic::response::{Code, Error, Format, render};

    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    sqlx::query("DROP TABLE track_genres")
        .execute(app.db.write())
        .await
        .unwrap();
    for method in ["search2", "search3"] {
        for (f, format) in [("json", Format::Json), ("xml", Format::Xml)] {
            let actual = body(&app, method, &params, f).await;
            let error = Error::new(Code::Generic, "internal error");
            assert_eq!(actual, render(Err(error), format));
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn a_decode_error_in_the_next_batch_never_sends_a_partial_document() {
    use melodico_server::subsonic::response::{Code, Error, Format, render};

    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    // Three available songs plus 510 more. Only the last one has invalid UTF-8.
    sqlx::query(
        "WITH RECURSIVE seq(n) AS (VALUES(5) UNION ALL SELECT n + 1 FROM seq WHERE n < 514)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires)
         SELECT n, 1, 2, n || '.flac', 1, 0, 'file-' || n,
                CASE WHEN n = 514 THEN CAST(x'ff' AS TEXT) ELSE 'Song' END,
                'song', 'flac', 'flac', 1, 0 FROM seq",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let first = found(&app, &params, "search3", "songCount=512").await;
    assert_eq!(first[2].len(), 512);
    for (f, format) in [("json", Format::Json), ("xml", Format::Xml)] {
        let actual = body(&app, "search3", &format!("{params}&songCount=513"), f).await;
        let error = Error::new(Code::Generic, "internal error");
        assert_eq!(actual, render(Err(error), format));
    }
    app.stop().await;
}
