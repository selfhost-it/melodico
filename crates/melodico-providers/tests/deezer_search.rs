//! The search of an album on Deezer against a fake server (wiremock), with synthetic editions of
//! one album: the edition of the files wins over its Deluxe and Live editions, an id or a link
//! reads that album alone, and a second search asks Deezer only for the words.

use melodico_core::db::testing::temp_db;
use melodico_providers::deezer::{Archive, Deezer, Error, Local};
use serde_json::{Value, json};
use url::Url;
use wiremock::matchers::{path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// The durations of the tracks of the files.
const FILES: [u32; 5] = [238, 261, 252, 227, 303];

/// The editions on Deezer: id, title, durations. Deezer lists the Live and the Deluxe first.
fn editions() -> Vec<(u64, &'static str, Vec<u32>)> {
    vec![
        (11, "Neon Tide (Live)", vec![256, 280, 270, 245, 330]),
        (
            12,
            "Neon Tide (Deluxe Edition)",
            [&FILES[..], &[251, 298, 312]].concat(),
        ),
        (13, "Neon Tide", FILES.to_vec()),
        (14, "Neon Tide Remixes", vec![344, 401, 365]),
    ]
}

fn local() -> Local {
    Local {
        title: "Neon Tide".into(),
        artist: Some("Halcyon Drive".into()),
        durations: FILES.to_vec(),
    }
}

fn album(id: u64, title: &str) -> Value {
    json!({
        "id": id, "title": title, "release_date": "2024-03-15", "label": "Tidewater Records",
        "record_type": "album", "genres": {"data": []}, "contributors": [],
        "artist": {"id": 7, "name": "Halcyon Drive"},
        "cover_xl": format!("https://cdn.example/{id}.jpg"), "nb_tracks": 0
    })
}

fn tracks(durations: &[u32]) -> Value {
    let data: Vec<Value> = durations
        .iter()
        .enumerate()
        .map(|(i, d)| {
            json!({"id": 100 + i, "title": format!("Track {i}"), "duration": d,
                   "track_position": i + 1, "disk_number": 1, "isrc": null,
                   "artist": {"id": 7, "name": "Halcyon Drive"}})
        })
        .collect();
    json!({"data": data, "total": durations.len()})
}

/// Answers the search `searches` times, and each edition and its tracks once at most.
async fn mount(server: &MockServer, searches: u64) {
    let found: Vec<Value> = editions()
        .iter()
        .map(|(id, title, durations)| {
            json!({"id": id, "title": title, "artist": {"id": 7, "name": "Halcyon Drive"},
                   "cover_xl": null, "nb_tracks": durations.len()})
        })
        .collect();
    Mock::given(path("/search/album"))
        .and(query_param("q", "Halcyon Drive Neon Tide"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": found, "total": 4})))
        .expect(searches)
        .mount(server)
        .await;
    for (id, title, durations) in editions() {
        Mock::given(path(format!("/album/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(album(id, title)))
            .expect(..=1)
            .mount(server)
            .await;
        Mock::given(path(format!("/album/{id}/tracks")))
            .respond_with(ResponseTemplate::new(200).set_body_json(tracks(&durations)))
            .expect(..=1)
            .mount(server)
            .await;
    }
}

async fn archive(server: &MockServer) -> (impl Sized, Archive) {
    let (data_dir, db) = temp_db().await;
    let deezer = Deezer::new(db, Url::parse(&server.uri()).unwrap()).unwrap();
    let archive = Archive::new(deezer, data_dir.path().join("deezer"));
    (data_dir, archive)
}

#[tokio::test]
async fn the_edition_of_the_files_wins_over_deluxe_and_live() {
    let server = MockServer::start().await;
    mount(&server, 2).await;
    let (_dir, archive) = archive(&server).await;
    let found = archive
        .find(" Halcyon Drive Neon Tide ", &local())
        .await
        .unwrap();
    let ids: Vec<u64> = found.iter().map(|f| f.id).collect();
    assert_eq!(ids[0], 13, "{found:#?}");
    assert_eq!(found[0].score, 100);
    assert_eq!(found[0].same_durations, 5);
    assert!(found.windows(2).all(|w| w[0].score >= w[1].score));
    let deluxe = found.iter().find(|f| f.id == 12).unwrap();
    assert_eq!(
        (deluxe.track_count, deluxe.label.as_deref()),
        (8, Some("Tidewater Records"))
    );
    assert_eq!(deluxe.release_date.as_deref(), Some("2024-03-15"));
    // Again: the albums come from the archive (`expect` checks it when the server drops).
    let again = archive
        .find("Halcyon Drive Neon Tide", &local())
        .await
        .unwrap();
    assert_eq!(again, found);
}

#[tokio::test]
async fn an_id_or_a_link_reads_that_album_alone() {
    let server = MockServer::start().await;
    mount(&server, 0).await;
    let (_dir, archive) = archive(&server).await;
    for query in ["12", "https://www.deezer.com/it/album/12"] {
        let found = archive.find(query, &local()).await.unwrap();
        assert_eq!(found.len(), 1, "{query}");
        assert_eq!(found[0].title, "Neon Tide (Deluxe Edition)");
    }
}

#[tokio::test]
async fn an_id_of_nothing_finds_nothing_and_no_words_call_nothing() {
    let server = MockServer::start().await;
    Mock::given(path("/album/99"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"error": {"code": 800, "message": "no data", "type": "DataException"}}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, archive) = archive(&server).await;
    assert_eq!(archive.find("99", &local()).await.unwrap(), Vec::new());
    assert_eq!(archive.find("   ", &local()).await.unwrap(), Vec::new());
}

#[tokio::test]
async fn an_album_deezer_cannot_give_whole_is_left_out() {
    let server = MockServer::start().await;
    mount(&server, 1).await;
    // The tracks of the Remixes end before their total.
    Mock::given(path("/album/14/tracks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [], "total": 3})))
        .with_priority(1)
        .mount(&server)
        .await;
    let (_dir, archive) = archive(&server).await;
    let found = archive
        .find("Halcyon Drive Neon Tide", &local())
        .await
        .unwrap();
    let ids: Vec<u64> = found.iter().map(|f| f.id).collect();
    assert_eq!(ids, [13, 12, 11], "{found:#?}");
}

#[tokio::test]
async fn a_link_to_an_album_deezer_cannot_give_is_an_error() {
    let server = MockServer::start().await;
    mount(&server, 0).await;
    Mock::given(path("/album/14/tracks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [], "total": 3})))
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(path("/album/12"))
        .respond_with(ResponseTemplate::new(503))
        .with_priority(1)
        .mount(&server)
        .await;
    let (_dir, archive) = archive(&server).await;
    let broken = archive
        .find("https://www.deezer.com/it/album/14", &local())
        .await;
    assert!(matches!(broken, Err(Error::Invalid(_))), "{broken:?}");
    let down = archive.find("12", &local()).await;
    assert!(matches!(down, Err(Error::Unreachable(_))), "{down:?}");
}

#[tokio::test]
async fn an_unreachable_deezer_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(path("/search/album"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let (_dir, archive) = archive(&server).await;
    let error = archive.find("Neon Tide", &local()).await.unwrap_err();
    assert!(matches!(error, Error::Unreachable(_)), "{error:?}");
}
