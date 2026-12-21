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
