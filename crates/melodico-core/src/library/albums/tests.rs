use super::*;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};
use crate::library::{Error, summary};

/// `LIBRARY` and `USER_DATA`, with the counts of the scan, and two more albums: "Blue" (1999) of
/// "Other" with a track of genre Soul, and an album whose only track is missing.
const MORE: &str = r"
UPDATE albums SET track_count = 2, disc_count = 1, duration_ms = 300000, year = 2010, added_at = 10
    WHERE id = 1;
UPDATE tracks SET duration_ms = 150000;
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES
    (3, 'Other', NULL, 'Other', 0),
    (4, 'Other/Blue', 3, 'Blue', 0),
    (5, 'Other/Gone', 3, 'Gone', 0);
INSERT INTO artists (id, name, sort_name, name_norm) VALUES (3, 'Other', 'other', 'other');
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, year, track_count, disc_count,
                    duration_ms, added_at) VALUES
    (2, 4, 'Blue', 'blue', 3, 1999, 1, 1, 100000, 20),
    (3, 5, 'Gone', 'gone', 3, 2001, 0, 0, 0, 30);
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, disc_no,
                    track_no, title, sort_title, duration_ms, codec, container, is_lossless,
                    is_hires, missing_since) VALUES
    (3, 2, 4, 'Other/Blue/01.mp3', 500, 0, 'fp3', 2, 1, 'Sky', 'sky', 100000, 'mp3', 'mp3', 0, 0,
     NULL),
    (4, 3, 5, 'Other/Gone/01.mp3', 500, 0, 'fp4', 1, 1, 'Lost', 'lost', 100000, 'mp3', 'mp3', 0, 0,
     5);
INSERT INTO track_genres (track_id, genre_id, position) VALUES (3, 2, 0);
INSERT INTO album_genres (album_id, genre_id, is_primary) VALUES (2, 2, 1);
";

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [LIBRARY, USER_DATA, MORE] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

fn ids(page: &Page<AlbumCard>) -> Vec<i64> {
    page.items.iter().map(|a| a.id).collect()
}

#[tokio::test]
async fn the_grid_shows_the_latest_albums_first_with_the_data_of_the_user() {
    let (_dir, db) = library().await;
    let page = list(&db, 1, &AlbumQuery::default()).await.unwrap();
    assert_eq!(ids(&page), [2, 1]);
    assert_eq!((page.total, page.next.as_deref()), (2, None));
    let album = &page.items[1];
    assert_eq!(album.artist.as_deref(), Some("Artist"));
    assert_eq!((album.plays, album.track_rating), (4, Some(5.0)));
    assert_eq!((album.favorite, page.items[0].favorite), (true, false));
    let other = list(&db, 2, &AlbumQuery::default()).await.unwrap();
    assert_eq!(
        (other.items[1].plays, other.items[1].track_rating),
        (1, Some(2.0))
    );
    assert!(!other.items[1].favorite);
}

#[tokio::test]
async fn each_sort_has_its_order() {
    let (_dir, db) = library().await;
    for (sort, order, expected) in [
        (AlbumSort::Title, None, [1, 2]),
        (AlbumSort::Title, Some(Direction::Desc), [2, 1]),
        (AlbumSort::Artist, None, [1, 2]),
        (AlbumSort::Year, None, [1, 2]),
        (AlbumSort::Plays, None, [1, 2]),
        (AlbumSort::Rating, None, [1, 2]),
        (AlbumSort::Rating, Some(Direction::Asc), [2, 1]),
    ] {
        let query = AlbumQuery {
            sort,
            order,
            ..AlbumQuery::default()
        };
        let page = list(&db, 1, &query).await.unwrap();
        assert_eq!(ids(&page), expected, "{sort:?} {order:?}");
    }
}

#[tokio::test]
async fn the_filters_narrow_the_grid() {
    let (_dir, db) = library().await;
    let q = AlbumQuery::default;
    for (query, expected) in [
        (
            AlbumQuery {
                genre: Some(1),
                ..q()
            },
            vec![1],
        ),
        (
            AlbumQuery {
                genre: Some(2),
                ..q()
            },
            vec![2, 1],
        ),
        (
            AlbumQuery {
                artist: Some(3),
                ..q()
            },
            vec![2],
        ),
        (
            AlbumQuery {
                year_from: Some(2000),
                ..q()
            },
            vec![1],
        ),
        (
            AlbumQuery {
                year_to: Some(2000),
                ..q()
            },
            vec![2],
        ),
        (
            AlbumQuery {
                favorites: true,
                ..q()
            },
            vec![1],
        ),
        (
            AlbumQuery {
                min_rating: Some(5),
                ..q()
            },
            vec![1],
        ),
    ] {
        let page = list(&db, 1, &query).await.unwrap();
        assert_eq!(ids(&page), expected, "{query:?}");
        assert_eq!(page.total, i64::try_from(expected.len()).unwrap());
    }
}

#[tokio::test]
async fn the_cursor_walks_every_page() {
    let (_dir, db) = library().await;
    for sort in [AlbumSort::Added, AlbumSort::Title, AlbumSort::Rating] {
        let mut query = AlbumQuery {
            sort,
            limit: Some(1),
            ..AlbumQuery::default()
        };
        let first = list(&db, 1, &query).await.unwrap();
        query.cursor.clone_from(&first.next);
        let second = list(&db, 1, &query).await.unwrap();
        assert_eq!((first.total, second.total), (2, 2));
        assert_eq!(second.next, None);
        let mut all = [ids(&first), ids(&second)].concat();
        all.sort_unstable();
        assert_eq!(all, [1, 2], "{sort:?}");
    }
    let cursor = list(
        &db,
        1,
        &AlbumQuery {
            limit: Some(1),
            ..AlbumQuery::default()
        },
    )
    .await
    .unwrap()
    .next;
    let other_sort = AlbumQuery {
        sort: AlbumSort::Title,
        cursor,
        ..AlbumQuery::default()
    };
    assert!(matches!(
        list(&db, 1, &other_sort).await,
        Err(Error::Invalid(_))
    ));
}

#[tokio::test]
async fn the_album_page_groups_the_tracks_by_disc() {
    let (_dir, db) = library().await;
    let page = album(&db, 1, 1).await.unwrap();
    assert_eq!(page.folder, "Artist/Album");
    assert_eq!((page.rating, page.favorite), (Some(4), true));
    assert_eq!((page.rated_count, page.track_rating), (1, Some(5.0)));
    assert_eq!((page.plays, page.last_played_at), (4, Some(300)));
    let genres: Vec<_> = page
        .genres
        .iter()
        .map(|g| (g.name.as_str(), g.primary))
        .collect();
    assert_eq!(genres, [("Jazz", true), ("Soul", false)]);
    assert_eq!(page.discs.len(), 1);
    let tracks = &page.discs[0].tracks;
    assert_eq!(tracks.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(tracks[0].guests[0].name, "Guest");
    assert_eq!(tracks[0].artists[0].name, "Artist");
    assert_eq!(tracks[0].genres.len(), 2);
    assert_eq!((tracks[1].favorite, tracks[1].disabled), (true, true));
    assert!(tracks[0].quality.lossless);
    let blue = album(&db, 1, 2).await.unwrap();
    assert_eq!(blue.discs[0].number, 2);
    assert_eq!((blue.rated_count, blue.track_rating), (0, None));
}

#[tokio::test]
async fn an_album_with_a_color_has_its_ambient_variant() {
    let (_dir, db) = library().await;
    sqlx::query("UPDATE albums SET dominant_color = '#e0e0e0' WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    let ambient = crate::color::ambient_hex("#e0e0e0");
    assert_ne!(ambient.as_deref(), Some("#e0e0e0"));
    let page = list(&db, 1, &AlbumQuery::default()).await.unwrap();
    let colors: Vec<_> = page.items.iter().map(|a| a.ambient_color.clone()).collect();
    assert_eq!(colors, [None, ambient.clone()]);
    assert_eq!(album(&db, 1, 1).await.unwrap().ambient_color, ambient);
}

#[tokio::test]
async fn an_album_without_tracks_is_not_found() {
    let (_dir, db) = library().await;
    for id in [3, 99] {
        assert!(matches!(album(&db, 1, id).await, Err(Error::NotFound)));
    }
}

#[tokio::test]
async fn the_summary_counts_what_is_present() {
    let (_dir, db) = library().await;
    let s = summary(&db).await.unwrap();
    assert_eq!((s.albums, s.tracks, s.duration_ms), (2, 3, 400_000));
}

#[tokio::test]
async fn favorites_lead_the_first_500_and_cursors_cross_the_group_boundary() {
    let (_dir, db) = library().await;
    sqlx::raw_sql(
        "WITH RECURSIVE seq(n) AS (SELECT 10 UNION ALL SELECT n+1 FROM seq WHERE n<509)
         INSERT INTO folders(id,path,name,mtime) SELECT n, 'Album '||n, 'Album '||n, 0 FROM seq;
         INSERT INTO albums(id,folder_id,title,sort_title,year,track_count,added_at)
         SELECT id,id,name,name,2026,1,100 FROM folders WHERE id >= 10;
         INSERT INTO album_genres(album_id, genre_id, is_primary)
         SELECT id,2,1 FROM albums WHERE id >= 10;",
    )
    .execute(db.write())
    .await
    .unwrap();
    let mut query = AlbumQuery {
        genre: Some(2),
        favorites_first: true,
        limit: Some(500),
        ..AlbumQuery::default()
    };
    let first = list(&db, 1, &query).await.unwrap();
    assert_eq!((first.total, first.items.len()), (502, 500));
    assert_eq!(&ids(&first)[..3], [1, 509, 508]);
    assert_eq!(first.items[0].group_key.as_deref(), Some("10"));
    let other = list(&db, 2, &query).await.unwrap();
    assert_eq!(&ids(&other)[..3], [509, 508, 507]);
    query.cursor = first.next;
    let last = list(&db, 1, &query).await.unwrap();
    assert_eq!(ids(&last), [10, 2]);
    assert!(last.next.is_none());
    query.favorites_first = false;
    assert!(matches!(list(&db, 1, &query).await, Err(Error::Invalid(_))));
}

#[tokio::test]
async fn all_sorts_group_only_the_current_users_favorites_in_either_direction() {
    let (_dir, db) = library().await;
    for sort in [
        AlbumSort::Added,
        AlbumSort::Title,
        AlbumSort::Artist,
        AlbumSort::Year,
        AlbumSort::Plays,
        AlbumSort::Rating,
    ] {
        for direction in [Direction::Asc, Direction::Desc] {
            let mut query = AlbumQuery {
                sort,
                order: Some(direction),
                favorites_first: true,
                limit: Some(1),
                ..AlbumQuery::default()
            };
            let first = list(&db, 1, &query).await.unwrap();
            assert_eq!(ids(&first), [1]);
            query.cursor = Some(first.next.unwrap());
            let second = list(&db, 1, &query).await.unwrap();
            assert_eq!(ids(&second), [2]);
            assert!(second.next.is_none());
        }
    }
}
