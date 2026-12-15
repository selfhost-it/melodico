//! The `edge` library against its catalog: a scan gives every outcome its scenarios
//! expect, covers included.

mod common;

use std::fmt::Debug;

use common::Lib;
use synthlib::catalog::{AlbumExpect, Scenario, Track};

#[tokio::test]
async fn the_edge_library_gives_what_its_catalog_expects() {
    let lib = Lib::new().await;
    synthlib::edge::build(&lib.root).unwrap();
    lib.scan().await;
    let mut wrong = Wrong::default();
    for scenario in synthlib::catalog::scenarios().unwrap() {
        for track in &scenario.tracks {
            check_track(&lib, &scenario, track, &mut wrong).await;
        }
        for album in &scenario.expect.albums {
            check_album(&lib, &scenario, album, &mut wrong).await;
        }
    }
    assert!(wrong.0.is_empty(), "{}", wrong.0.join("\n"));
}

/// What differs from the catalog.
#[derive(Default)]
struct Wrong(Vec<String>);

impl Wrong {
    fn check<T: Debug + PartialEq + ?Sized>(&mut self, at: &str, what: &str, want: &T, got: &T) {
        if want != got {
            self.0
                .push(format!("{at}: {what} {got:?}, expected {want:?}"));
        }
    }
}

fn join(dir: &str, path: &str) -> String {
    if dir.is_empty() || path.is_empty() {
        format!("{dir}{path}")
    } else {
        format!("{dir}/{path}")
    }
}

async fn check_track(lib: &Lib, scenario: &Scenario, track: &Track, wrong: &mut Wrong) {
    let path = join(&scenario.dir, &track.file);
    let found: Option<(i64, String, Option<i64>)> =
        sqlx::query_as("SELECT id, title, disc_no FROM tracks WHERE path = ?")
            .bind(&path)
            .fetch_optional(lib.db.read())
            .await
            .unwrap();
    // A file the scan skips: `expect.skipped` of its scenario, checked by the walk tests.
    let Some((id, title, disc)) = found else {
        return;
    };
    let expect = &track.expect;
    if let Some(want) = &expect.title {
        wrong.check(&path, "title", want, &title);
    }
    if let Some(want) = &expect.artists {
        wrong.check(&path, "artists", want, &artists(lib, id, "").await);
    }
    if let Some(want) = &expect.featured {
        wrong.check(&path, "featured", want, &artists(lib, id, "featured").await);
    }
    if let Some(want) = &expect.genres {
        let got: Vec<String> = sqlx::query_scalar(
            "SELECT g.name FROM track_genres tg JOIN genres g ON g.id = tg.genre_id
             WHERE tg.track_id = ? ORDER BY tg.position",
        )
        .bind(id)
        .fetch_all(lib.db.read())
        .await
        .unwrap();
        wrong.check(&path, "genres", want, &got);
    }
    if let Some(want) = expect.disc {
        wrong.check(&path, "disc", &Some(i64::from(want)), &disc);
    }
}

/// The names shown of the artists of the track `id`, in order; only those of `role` if given.
async fn artists(lib: &Lib, id: i64, role: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT a.name FROM track_artists ta JOIN artists a ON a.id = ta.artist_id
         WHERE ta.track_id = ? AND (? = '' OR ta.role = ?) ORDER BY ta.position",
    )
    .bind(id)
    .bind(role)
    .bind(role)
    .fetch_all(lib.db.read())
    .await
    .unwrap()
}

type AlbumRow = (
    String,
    Option<i64>,
    Option<String>,
    String,
    String,
    Option<String>,
    i64,
    i64,
    String,
    Option<String>,
);

async fn check_album(lib: &Lib, scenario: &Scenario, album: &AlbumExpect, wrong: &mut Wrong) {
    let dir = join(&scenario.dir, &album.dir);
    let row: Option<AlbumRow> = sqlx::query_as(
        "SELECT a.title, a.year, a.format_summary, ar.name, ar.name_norm,
                (SELECT name FROM genres WHERE id = a.genre_primary_id), a.track_count, a.disc_count,
                a.cover_source, a.cover_ref
         FROM albums a
         JOIN folders f ON f.id = a.folder_id
         JOIN artists ar ON ar.id = a.album_artist_id
         WHERE f.path = ?",
    )
    .bind(&dir)
    .fetch_optional(lib.db.read())
    .await
    .unwrap();
    let Some((title, year, format, artist, artist_norm, genre, tracks, discs, source, reference)) =
        row
    else {
        wrong.0.push(format!("{dir}: no album"));
        return;
    };
    wrong.check(&dir, "title", &album.title, &title);
    if let Some(want) = &album.artist {
        wrong.check(&dir, "artist", want, &artist);
    }
    if album.various {
        wrong.check(&dir, "artist", "various artists", &artist_norm);
    }
    if let Some(want) = &album.genre {
        wrong.check(&dir, "genre", &Some(want.clone()), &genre);
    }
    if let Some(want) = album.year {
        wrong.check(&dir, "year", &Some(i64::from(want)), &year);
    }
    if let Some(want) = &album.format_summary {
        wrong.check(&dir, "format", &Some(want.clone()), &format);
    }
    wrong.check(
        &dir,
        "tracks",
        &i64::try_from(album.tracks).unwrap(),
        &tracks,
    );
    if let Some(want) = album.discs {
        wrong.check(&dir, "discs", &i64::from(want), &discs);
    }
    // "none", "embedded", or the name of the folder image.
    if let Some(want) = &album.cover {
        let got = match source.as_str() {
            "folder" => reference.as_deref().and_then(|r| r.rsplit('/').next()),
            other => Some(other),
        };
        wrong.check(&dir, "cover", &Some(want.as_str()), &got);
    }
}
