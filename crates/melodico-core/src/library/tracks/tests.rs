use super::*;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};
use crate::library::page::Direction;

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [
        LIBRARY,
        USER_DATA,
        "UPDATE tracks SET is_hires = 1, bitrate = 3000 WHERE id = 2",
    ] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

async fn ids(db: &Db, query: TrackQuery) -> Vec<i64> {
    let page = list(db, 1, &query).await.unwrap();
    page.items.iter().map(|t| t.id).collect()
}

#[tokio::test]
async fn every_sort_orders_the_tracks() {
    let (_dir, db) = library().await;
    for (sort, expected) in [
        (TrackSort::Title, [1, 2]),
        (TrackSort::Artist, [1, 2]),
        (TrackSort::Album, [1, 2]),
        (TrackSort::Genre, [1, 2]),
        // Equal keys: the ids follow the direction, descending.
        (TrackSort::Year, [2, 1]),
        (TrackSort::Added, [2, 1]),
        (TrackSort::Duration, [2, 1]),
        (TrackSort::Rating, [1, 2]),
        (TrackSort::Plays, [1, 2]),
        (TrackSort::Last, [1, 2]),
        (TrackSort::Quality, [2, 1]),
    ] {
        let query = TrackQuery {
            sort,
            ..TrackQuery::default()
        };
        assert_eq!(ids(&db, query).await, expected, "{sort:?}");
        let query = TrackQuery {
            sort,
            order: Some(Direction::Desc),
            limit: Some(1),
            ..TrackQuery::default()
        };
        let first = list(&db, 1, &query).await.unwrap();
        let next = TrackQuery {
            cursor: first.next.clone(),
            ..query
        };
        let second = list(&db, 1, &next).await.unwrap();
        assert_eq!((first.total, second.items.len()), (2, 1), "{sort:?}");
        assert_ne!(first.items[0].id, second.items[0].id, "{sort:?}");
    }
}

#[tokio::test]
async fn the_filters_narrow_the_tracks() {
    let (_dir, db) = library().await;
    let q = TrackQuery::default;
    for (query, expected) in [
        (
            TrackQuery {
                genre: Some(2),
                ..q()
            },
            vec![1],
        ),
        (
            TrackQuery {
                min_rating: Some(1),
                ..q()
            },
            vec![1],
        ),
        (
            TrackQuery {
                favorites: true,
                ..q()
            },
            vec![2],
        ),
        (
            TrackQuery {
                disabled: true,
                ..q()
            },
            vec![2],
        ),
        (
            TrackQuery {
                quality: Some(QualityClass::Hires),
                ..q()
            },
            vec![2],
        ),
        (
            TrackQuery {
                quality: Some(QualityClass::Lossy),
                ..q()
            },
            vec![],
        ),
        (
            TrackQuery {
                year_from: Some(2000),
                ..q()
            },
            vec![],
        ),
        (
            TrackQuery {
                folder: "Artist".into(),
                ..q()
            },
            vec![1, 2],
        ),
        (
            TrackQuery {
                folder: "Artist/Album".into(),
                ..q()
            },
            vec![1, 2],
        ),
        (
            TrackQuery {
                folder: "Art".into(),
                ..q()
            },
            vec![],
        ),
    ] {
        assert_eq!(ids(&db, query.clone()).await, expected, "{query:?}");
    }
    sqlx::query("DELETE FROM plays WHERE track_id = 2")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(
        ids(
            &db,
            TrackQuery {
                unplayed: true,
                ..q()
            }
        )
        .await,
        [2]
    );
}

#[tokio::test]
async fn a_draw_comes_from_the_whole_filtered_list_in_its_order() {
    let (_dir, db) = library().await;
    // Track 2 is disabled. 1000 more, half of them lossy: by title "1000" comes before "12".
    sqlx::raw_sql(
        "WITH RECURSIVE n(i) AS (SELECT 3 UNION ALL SELECT i + 1 FROM n WHERE i < 1002)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             track_no, title, sort_title, codec, container, is_lossless, is_hires)
         SELECT i, 1, 2, 'Artist/Album/' || i, 1, 0, 'fp' || i, i, i, i, 'mp3', 'mp3', i % 2, 0
         FROM n",
    )
    .execute(db.write())
    .await
    .unwrap();
    let lossy = TrackQuery {
        sort: TrackSort::Title,
        quality: Some(QualityClass::Lossy),
        limit: Some(500),
        ..TrackQuery::default()
    };
    let query = TrackQuery {
        random: true,
        limit: Some(100),
        ..lossy.clone()
    };
    let page = list(&db, 1, &query).await.unwrap();
    assert_eq!((page.items.len(), page.total, page.next), (100, 100, None));
    let drawn: Vec<i64> = page.items.iter().map(|t| t.id).collect();
    assert!(drawn.iter().all(|id| id % 2 == 0), "the filter: {drawn:?}");
    // About 50 of the 100 are above 502; of the first 100 of the list, 2.
    let late = drawn.iter().filter(|id| **id > 502).count();
    assert!((20..80).contains(&late), "{late} of {drawn:?}");
    let mut listed = ids(&db, lossy).await;
    listed.retain(|id| drawn.contains(id));
    assert_eq!(drawn, listed, "the order of the list");
    assert_ne!(ids(&db, query).await, drawn, "a new draw each time");

    let all = TrackQuery {
        random: true,
        genre: Some(1),
        ..TrackQuery::default()
    };
    assert_eq!(ids(&db, all).await, [1], "a disabled track stays out");
}

#[tokio::test]
async fn by_ids_reads_replay_gain_from_the_original_file_tags() {
    let (_dir, db) = library().await;
    sqlx::query(
        r#"UPDATE tracks SET file_tags = '{"replay_gain":{
        "track_gain":-7.23,"track_peak":0.99,"album_gain":-6.5,"album_peak":1.0
    }}' WHERE id = 1"#,
    )
    .execute(db.write())
    .await
    .unwrap();

    let tracks = by_ids(&db, 1, &[1, 2]).await.unwrap();
    assert_eq!(
        tracks[&1].replay_gain,
        ReplayGain {
            track_gain: Some(-7.23),
            track_peak: Some(0.99),
            album_gain: Some(-6.5),
            album_peak: Some(1.0),
        }
    );
    assert_eq!(tracks[&2].replay_gain, ReplayGain::default());
}
