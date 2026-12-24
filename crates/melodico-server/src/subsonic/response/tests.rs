use std::time::Duration;

use serde_json::json;

use super::{Code, Error, Format, Payload, Reply, payload, render, respond};

const SERVER: &str = env!("CARGO_PKG_VERSION");

fn wrong() -> Reply {
    Err(Error::new(
        Code::WrongCredentials,
        "Wrong username or password",
    ))
}

#[test]
fn ping_in_xml() {
    assert_eq!(
        render(Ok(Payload::new()), Format::Xml),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><subsonic-response xmlns="http://subsonic.org/restapi" openSubsonic="true" serverVersion="{SERVER}" status="ok" type="melodico" version="1.16.1"/>"#
        )
    );
}

#[test]
fn ping_in_json() {
    assert_eq!(
        render(Ok(Payload::new()), Format::Json),
        format!(
            r#"{{"subsonic-response":{{"openSubsonic":true,"serverVersion":"{SERVER}","status":"ok","type":"melodico","version":"1.16.1"}}}}"#
        )
    );
}

#[test]
fn an_error_in_xml() {
    assert_eq!(
        render(wrong(), Format::Xml),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><subsonic-response xmlns="http://subsonic.org/restapi" openSubsonic="true" serverVersion="{SERVER}" status="failed" type="melodico" version="1.16.1"><error code="40" message="Wrong username or password"/></subsonic-response>"#
        )
    );
}

#[test]
fn an_error_in_json() {
    assert_eq!(
        render(wrong(), Format::Json),
        format!(
            r#"{{"subsonic-response":{{"error":{{"code":40,"message":"Wrong username or password"}},"openSubsonic":true,"serverVersion":"{SERVER}","status":"failed","type":"melodico","version":"1.16.1"}}}}"#
        )
    );
}

#[test]
fn objects_arrays_and_text_become_elements() {
    let reply = Ok(payload(json!({
        "musicFolders": { "musicFolder": [{ "id": 1, "name": "A & <B>" }, { "id": 2, "name": "\"C\"" }] },
        "user": { "username": "giulia", "email": null, "folder": [1, 3], "adminRole": false },
        "genre": { "songCount": 2, "value": "Rock & Roll" },
    })));
    let xml = render(reply, Format::Xml);
    let body = xml.split_once("version=\"1.16.1\">").unwrap().1;
    assert_eq!(
        body,
        concat!(
            r#"<genre songCount="2">Rock &amp; Roll</genre>"#,
            r#"<musicFolders><musicFolder id="1" name="A &amp; &lt;B&gt;"/><musicFolder id="2" name="&quot;C&quot;"/></musicFolders>"#,
            r#"<user adminRole="false" username="giulia"><folder>1</folder><folder>3</folder></user>"#,
            "</subsonic-response>"
        )
    );
}

#[test]
fn the_format_is_xml_unless_json_is_asked() {
    assert_eq!(Format::parse(Some("json")), Format::Json);
    for f in [None, Some("xml"), Some("other")] {
        assert_eq!(Format::parse(f), Format::Xml);
    }
}

#[test]
fn too_many_attempts_is_a_429_with_retry_after() {
    let mut error = Error::new(Code::Generic, "too many failed attempts");
    error.retry_after = Some(Duration::from_millis(1500));
    let response = respond(Err(error), Format::Xml);
    assert_eq!(response.status(), 429);
    assert_eq!(response.headers()["retry-after"], "2");
    assert_eq!(
        respond(wrong(), Format::Json).status(),
        200,
        "other errors are answers"
    );
}

#[test]
fn the_scalars_of_the_info_of_an_artist_are_elements_in_xml() {
    let info =
        payload(json!({ "artistInfo2": { "biography": "", "similarArtist": [{ "id": "ar-2" }] } }));
    let xml = render(Ok(info), Format::Xml);
    assert!(
        xml.ends_with(r#"<artistInfo2><biography></biography><similarArtist id="ar-2"/></artistInfo2></subsonic-response>"#),
        "{xml}"
    );
}

#[test]
fn the_children_of_the_info_come_in_the_order_of_the_schema() {
    let info = payload(json!({ "artistInfo2": {
        "biography": "",
        "similarArtist": [{ "id": "ar-2" }, { "id": "ar-3" }],
        "smallImageUrl": "s",
        "mediumImageUrl": "m",
        "largeImageUrl": "l",
    } }));
    let xml = render(Ok(info), Format::Xml);
    assert!(
        xml.ends_with(concat!(
            "<artistInfo2><biography></biography><smallImageUrl>s</smallImageUrl>",
            "<mediumImageUrl>m</mediumImageUrl><largeImageUrl>l</largeImageUrl>",
            r#"<similarArtist id="ar-2"/><similarArtist id="ar-3"/></artistInfo2></subsonic-response>"#,
        )),
        "{xml}"
    );
    let info = payload(json!({ "albumInfo": {
        "largeImageUrl": "l", "mediumImageUrl": "m", "notes": "", "smallImageUrl": "s",
    } }));
    let xml = render(Ok(info), Format::Xml);
    assert!(
        xml.ends_with(concat!(
            "<albumInfo><notes></notes><smallImageUrl>s</smallImageUrl>",
            "<mediumImageUrl>m</mediumImageUrl><largeImageUrl>l</largeImageUrl></albumInfo>",
            "</subsonic-response>",
        )),
        "{xml}"
    );
}

/// Sample a single page in a fresh process. Separate the catalog and encoding
/// phases from HTTP, authentication and the response transfer to the client.
#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "manual Linux memory profile with a synthetic catalog"]
async fn search_memory_by_phase() {
    use crate::subsonic::items;
    use melodico_core::{catalog, db::Db};
    use sha2::{Digest, Sha256};
    use std::{env, fs, time::Instant};

    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let fixture = fs::read_to_string(env::var("SEARCH_FIXTURE").unwrap()).unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(fixture.as_str()))
        .execute(db.write())
        .await
        .unwrap();
    let format = Format::parse(Some(&env::var("SEARCH_FORMAT").unwrap()));
    let ids = (1..=10_000).collect::<Vec<i64>>();
    let mode = env::var("SEARCH_MODE").unwrap();
    fs::write("/proc/self/clear_refs", "5\n").unwrap();
    let start = Instant::now();
    let snapshot = |label: &str| {
        let status = fs::read_to_string("/proc/self/status").unwrap();
        let kib = |field: &str| {
            status
                .lines()
                .find_map(|line| line.strip_prefix(field))
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
        };
        println!(
            "{mode} {format:?} {label} {:?} VmHWM={} RssAnon={} KiB",
            start.elapsed(),
            kib("VmHWM:"),
            kib("RssAnon:")
        );
    };
    snapshot("start");
    let bytes: axum::body::Bytes = if mode == "tree" {
        let songs = catalog::songs(&db, 1, &ids).await.unwrap();
        snapshot("models");
        let values = songs.iter().map(items::song).collect::<Vec<_>>();
        snapshot("converted");
        drop(songs);
        let found = super::object([
            ("artist", json!([])),
            ("album", json!([])),
            ("song", values.into()),
        ]);
        let data = super::object([("searchResult3", found.into())]);
        render(Ok(data), format).into()
    } else {
        let batch = mode.parse::<usize>().unwrap();
        let mut writer = super::Search::new(format, true);
        writer.list("album", std::iter::empty());
        writer.list("artist", std::iter::empty());
        for (i, chunk) in ids.chunks(batch).enumerate() {
            let songs = catalog::songs(&db, 1, chunk).await.unwrap();
            if i == 0 {
                snapshot("first_models");
            }
            writer.list("song", songs.into_iter().map(|song| items::song(&song)));
        }
        let body = writer.finish().into_body();
        axum::body::to_bytes(body, usize::MAX).await.unwrap()
    };
    snapshot("serialized");
    println!(
        "bytes={} sha256={}",
        bytes.len(),
        hex::encode(Sha256::digest(&bytes))
    );
    drop(bytes);
    snapshot("dropped");
    db.close().await;
}

#[tokio::test]
async fn repeated_batches_form_one_array_in_the_search_envelope() {
    use axum::body::to_bytes;

    for format in [Format::Json, Format::Xml] {
        let mut writer = super::Search::new(format, true);
        writer.list("album", std::iter::empty());
        writer.list("artist", std::iter::empty());
        let a = json!({"title":"[]", "artists":[]});
        let b = json!({"title":"<song/>"});
        writer.list("song", std::iter::once(a.clone()));
        writer.list("song", std::iter::empty());
        writer.list("song", std::iter::once(b.clone()));
        let body = writer.finish().into_body();
        let data = payload(json!({"searchResult3":{"album":[], "artist":[], "song":[a, b]}}));
        let expected = render(Ok(data), format);
        assert_eq!(to_bytes(body, usize::MAX).await.unwrap(), expected);
    }
}
