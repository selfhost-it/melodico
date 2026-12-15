//! The models of the Deezer client against responses of the real API, recorded once
//! and served by a fake server.

use std::collections::BTreeSet;

use melodico_core::db::testing::temp_db;
use melodico_providers::deezer::{Deezer, Error};
use url::Url;
use wiremock::matchers::{path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A recorded response: the file, the path and the query that Deezer answered with it.
type Fixture = (
    &'static str,
    &'static str,
    Option<(&'static str, &'static str)>,
);

const FIXTURES: [Fixture; 12] = [
    ("album-12047934", "/album/12047934", None),
    (
        "album-12047934-tracks",
        "/album/12047934/tracks",
        Some(("limit", "500")),
    ),
    ("album-1008532341", "/album/1008532341", None),
    (
        "album-1008532341-tracks",
        "/album/1008532341/tracks",
        Some(("limit", "500")),
    ),
    ("album-6575789", "/album/6575789", None),
    (
        "album-6575789-tracks",
        "/album/6575789/tracks",
        Some(("limit", "500")),
    ),
    ("album-0", "/album/0", None),
    ("artist-27", "/artist/27", None),
    ("search-album", "/search/album", Some(("q", SEARCH))),
    ("search-album-empty", "/search/album", Some(("q", NOTHING))),
    ("search-artist", "/search/artist", Some(("q", "daft punk"))),
    (
        "search-artist-empty",
        "/search/artist",
        Some(("q", NOTHING)),
    ),
];
const SEARCH: &str = "daft punk random access memories";
const NOTHING: &str = "zzqxv melodico nessun risultato";

/// A client of a fake server that answers with the fixtures; keep the first values as long as it.
async fn deezer() -> (impl Sized, MockServer, Deezer) {
    let server = MockServer::start().await;
    for (name, route, query) in FIXTURES {
        let file = format!(
            "{}/tests/fixtures/deezer/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let body = std::fs::read(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
        let response = ResponseTemplate::new(200).set_body_raw(body, "application/json");
        let mock = Mock::given(path(route));
        let mock = match query {
            Some((key, value)) => mock.and(query_param(key, value)),
            None => mock,
        };
        mock.respond_with(response).mount(&server).await;
    }
    let (dir, db) = temp_db().await;
    let deezer = Deezer::new(db, Url::parse(&server.uri()).unwrap()).unwrap();
    (dir, server, deezer)
}

#[tokio::test]
async fn an_album_with_two_discs() {
    let (_dir, _server, deezer) = deezer().await;
    let album = deezer.album(12_047_934).await.unwrap();
    assert_eq!(album.title, "The Beatles (Remastered 2009)");
    assert_eq!(album.artist.name, "The Beatles");
    assert_eq!(album.nb_tracks, 30);
    assert_eq!(album.release_date.as_deref(), Some("2015-12-24"));
    assert_eq!(album.label.as_deref(), Some("EMI Catalogue"));
    assert!(album.cover_xl.unwrap().contains("1000x1000"));
    let tracks = deezer.album_tracks(12_047_934).await.unwrap();
    assert_eq!(tracks.len(), 30);
    let discs: BTreeSet<u32> = tracks.iter().map(|t| t.disk_number).collect();
    assert_eq!(discs, BTreeSet::from([1, 2]));
    let second = tracks.iter().find(|t| t.disk_number == 2).unwrap();
    assert_eq!(second.track_position, 1);
    let first = &tracks[0];
    assert_eq!(first.title, "Back In The U.S.S.R. (Remastered 2009)");
    assert_eq!(first.title_short, "Back In The U.S.S.R.");
    assert_eq!(first.title_version, "(Remastered 2009)");
    assert!(first.duration > 0);
    assert!(tracks.iter().all(|t| t.isrc.is_some()));
}

#[tokio::test]
async fn an_album_with_a_guest() {
    let (_dir, _server, deezer) = deezer().await;
    let album = deezer.album(1_008_532_341).await.unwrap();
    assert_eq!(album.artist.name, "JAY Z");
    let roles: Vec<(&str, &str)> = album
        .contributors
        .iter()
        .map(|c| (c.name.as_str(), c.role.as_str()))
        .collect();
    assert_eq!(roles, [("JAY Z", "Main"), ("Alicia Keys", "Featured")]);
    let tracks = deezer.album_tracks(1_008_532_341).await.unwrap();
    assert_eq!(tracks.len(), 2);
    assert!(tracks.iter().all(|t| t.artist.name == "JAY Z"));
}

#[tokio::test]
async fn an_album_with_several_genres_and_guests_in_the_titles() {
    let (_dir, _server, deezer) = deezer().await;
    let album = deezer.album(6_575_789).await.unwrap();
    let genres: Vec<&str> = album.genres.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(genres, ["Dance", "Pop"]);
    let tracks = deezer.album_tracks(6_575_789).await.unwrap();
    assert_eq!(tracks.len(), 13);
    let crush = &tracks[4];
    assert_eq!(crush.title_short, "Instant Crush");
    assert_eq!(crush.title_version, "(feat. Julian Casablancas)");
    // The tracks of an album come without contributors.
    assert!(tracks.iter().all(|t| t.contributors.is_empty()));
}

#[tokio::test]
async fn an_artist() {
    let (_dir, _server, deezer) = deezer().await;
    let artist = deezer.artist(27).await.unwrap();
    assert_eq!(artist.name, "Daft Punk");
    assert!(artist.picture_xl.unwrap().contains("1000x1000"));
}

#[tokio::test]
async fn searches_with_and_without_results() {
    let (_dir, _server, deezer) = deezer().await;
    let albums = deezer.search_albums(SEARCH).await.unwrap();
    assert_eq!(albums[0].id, 6_575_789);
    assert_eq!(albums[0].artist.name, "Daft Punk");
    assert_eq!(albums[0].nb_tracks, 13);
    assert_eq!(deezer.search_albums(NOTHING).await.unwrap(), Vec::new());
    let artists = deezer.search_artists("daft punk").await.unwrap();
    assert_eq!(artists.len(), 25);
    assert_eq!(artists[0].name, "Daft Punk");
    assert_eq!(deezer.search_artists(NOTHING).await.unwrap(), Vec::new());
}

#[tokio::test]
async fn an_album_that_does_not_exist() {
    let (_dir, _server, deezer) = deezer().await;
    let result = deezer.album(0).await;
    assert!(matches!(result, Err(Error::NotFound)), "{result:?}");
}
