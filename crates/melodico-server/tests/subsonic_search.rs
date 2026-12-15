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
