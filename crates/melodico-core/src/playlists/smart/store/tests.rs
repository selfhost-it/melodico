use serde_json::{Value, json};

use super::super::name::phrase;
use super::*;
use crate::playlists::tests::library;
use crate::playlists::{AlbumCover, Edit, collage_albums, show, update};

fn def(rules: Value) -> Definition {
    let mut def = json!({"v": 1, "match": "all", "order": "title", "limit": 10});
    def["rules"] = rules;
    serde_json::from_value(def).unwrap()
}

fn ids(page: &Playlist) -> Vec<i64> {
    page.tracks.iter().map(|e| e.track_id).collect()
}

#[test]
fn the_rules_suggest_a_name_in_both_languages() {
    let name = |genre, stars| {
        let Names { it, en } = phrase(genre, stars);
        (it, en)
    };
    let both = name(Some("Elettronica"), Some(4));
    assert_eq!(
        both,
        (
            "Elettronica da 4 stelle".into(),
            "Elettronica, 4 stars and up".into()
        )
    );
    assert_eq!(name(Some("Jazz"), Some(1)).0, "Jazz da 1 stella");
    assert_eq!(name(Some("Jazz"), None).0, "Jazz · smart");
    assert_eq!(
        name(None, Some(3)),
        ("Voto 3 e più".into(), "Rated 3 and up".into())
    );
    assert_eq!(
        name(None, None),
        ("Nuova playlist smart".into(), "New smart playlist".into())
    );
}

#[tokio::test]
async fn a_smart_playlist_opens_with_its_tracks_now() {
    let (_dir, db) = library().await;
    let jazz = def(json!([{"field": "genre", "op": "is", "value": 1}]));
    let id = create(&db, 1, " Jazz ", "", &jazz).await.unwrap();
    let mine = show(&db, 1, id).await.unwrap();
    assert_eq!(
        (mine.summary.name.as_str(), mine.summary.kind.as_str()),
        ("Jazz", "smart")
    );
    assert_eq!(mine.smart, Some(jazz));
    assert_eq!(mine.rule_genres[0].name, "Jazz");
    assert_eq!(mine.rule_artists, []);
    assert_eq!(ids(&mine), [1], "Anna disabled Two, Three is missing");
    assert_eq!(mine.summary.track_count, 1);
    let listed = crate::playlists::list(&db, 1).await.unwrap();
    let summary = listed.iter().find(|s| s.id == id).unwrap();
    assert_eq!(
        (summary.track_count, summary.duration_ms),
        (mine.summary.track_count, mine.summary.duration_ms),
        "the list counts the tracks of the rules"
    );
    assert_eq!(mine.tracks[0].track.as_ref().unwrap().rating, Some(5));
    let shared = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    update(&db, 1, id, &shared).await.unwrap();
    let seen = show(&db, 2, id).await.unwrap();
    assert_eq!(ids(&seen), [1], "the data of the owner count");
    assert_eq!(
        seen.tracks[0].track.as_ref().unwrap().rating,
        Some(2),
        "as Bruno sees it"
    );
    let after = crate::playlists::page(&db, 1, id, Some(1), 10)
        .await
        .unwrap();
    assert_eq!((after.tracks.len(), after.summary.track_count), (0, 1));
}

#[tokio::test]
async fn a_draw_comes_from_the_whole_playlist_within_its_limit_in_its_order() {
    let (_dir, db) = library().await;
    // The tracks 4 to 1003, by title from the last to the first. Bruno disabled the even ones.
    sqlx::raw_sql(
        "WITH RECURSIVE n(i) AS (SELECT 4 UNION ALL SELECT i + 1 FROM n WHERE i < 1003)
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires)
         SELECT i, 1, 2, 'Artist/Album/' || i, 1, 0, 'f' || i, i, printf('%04d', 1003 - i), 'flac',
                'flac', 1, 0 FROM n;
         INSERT INTO disabled_tracks (user_id, track_id)
         SELECT 2, id FROM tracks WHERE id > 3 AND id % 2 = 0",
    )
    .execute(db.write())
    .await
    .unwrap();
    let first = Definition {
        limit: Some(800),
        ..def(json!([]))
    };
    let id = create(&db, 1, "First", "", &first).await.unwrap();
    let shared = Edit {
        shared: Some(true),
        ..Edit::default()
    };
    update(&db, 1, id, &shared).await.unwrap();
    let draw = |user| crate::playlists::page(&db, user, id, None, 500);

    let page = draw(1).await.unwrap();
    assert_eq!((page.summary.track_count, page.tracks.len()), (800, 500));
    let positions: Vec<i64> = page.tracks.iter().map(|e| e.position).collect();
    assert_eq!(positions, (0..500).collect::<Vec<i64>>());
    let drawn = ids(&page);
    assert!(
        drawn.iter().all(|id| (204..=1003).contains(id)),
        "{drawn:?}"
    );
    assert!(drawn.is_sorted_by(|a, b| a > b), "by title: {drawn:?}");
    // 3 in 8 come after the first 500, the ones its page shows: about 187.
    let late = drawn.iter().filter(|id| **id < 504).count();
    assert!((100..275).contains(&late), "{late} of {drawn:?}");
    assert_ne!(ids(&draw(1).await.unwrap()), drawn, "a new draw each time");

    let others = ids(&draw(2).await.unwrap());
    let odd = (204..=1003).rev().filter(|id| id % 2 == 1);
    assert_eq!(others, odd.collect::<Vec<i64>>());
}

#[tokio::test]
async fn a_smart_playlist_deleted_while_the_list_is_read_drops_out() {
    let (_dir, db) = library().await;
    let jazz = def(json!([{"field": "genre", "op": "is", "value": 1}]));
    let gone = create(&db, 1, "Gone", "", &jazz).await.unwrap();
    let kept = create(&db, 1, "Kept", "", &jazz).await.unwrap();
    let rows = crate::playlists::list(&db, 1).await.unwrap();
    crate::playlists::delete(&db, 1, gone).await.unwrap();
    let rows = crate::playlists::read::counted(&db, rows).await.unwrap();
    assert!(
        rows.iter().all(|s| s.id != gone),
        "no 404 for the whole list"
    );
    let summary = rows.iter().find(|s| s.id == kept).unwrap();
    assert_eq!(summary.track_count, 1, "the others stay, counted");
}

#[tokio::test]
async fn the_rules_are_checked_and_saved_on_a_smart_playlist_only() {
    let (_dir, db) = library().await;
    let bad = def(json!([{"field": "rating", "op": "gte", "value": 9}]));
    let Err(Error::Rules(problems)) = create(&db, 1, "Bad", "", &bad).await else {
        panic!("invalid rules are refused");
    };
    assert_eq!(problems[0].rule, Some(0));
    let id = create(&db, 1, "Top", "", &def(json!([]))).await.unwrap();
    let three = def(json!([{"field": "rating", "op": "eq", "value": 3}]));
    let edit = |smart| Edit {
        smart: Some(smart),
        ..Edit::default()
    };
    update(&db, 1, id, &edit(three.clone())).await.unwrap();
    assert_eq!(ids(&show(&db, 1, id).await.unwrap()), Vec::<i64>::new());
    assert!(matches!(
        update(&db, 1, id, &edit(bad.clone())).await,
        Err(Error::Rules(_))
    ));
    assert_eq!(show(&db, 1, id).await.unwrap().smart, Some(three));
    let columns: (Option<String>, Option<i64>) =
        sqlx::query_as("SELECT sort, limit_n FROM playlists WHERE id = ?")
            .bind(id)
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(columns, (Some("title".into()), Some(10)));
    let manual = crate::playlists::create(&db, 1, "Manual", "")
        .await
        .unwrap();
    let refused = update(&db, 1, manual, &edit(def(json!([])))).await;
    assert_eq!(
        refused,
        Err(Error::Invalid("only a smart playlist has rules"))
    );
    assert_eq!(
        update(&db, 2, id, &edit(def(json!([])))).await,
        Err(Error::NotFound)
    );
}

#[tokio::test]
async fn the_preview_counts_each_rule_and_suggests_a_name() {
    let (_dir, db) = library().await;
    let rules = json!([
        {"field": "genre", "op": "is", "value": 2},
        {"field": "rating", "op": "gte", "value": 4},
        {"field": "favorite", "op": "is", "value": true}
    ]);
    let all = preview(&db, 1, &def(rules.clone()), 0, 0, PREVIEW)
        .await
        .unwrap();
    assert_eq!((all.total, all.matched, all.hits), (0, 0, vec![1, 1, 0]));
    assert_eq!(all.name.it, "Soul da 4 stelle");
    let mut any = def(rules);
    any.matching = super::super::Match::Any;
    let any = preview(&db, 1, &any, 0, 0, PREVIEW).await.unwrap();
    let found: Vec<i64> = any.tracks.iter().map(|t| t.id).collect();
    assert_eq!((any.total, found), (1, vec![1]));
    let past = preview(&db, 1, &def(json!([])), 0, 1, PREVIEW)
        .await
        .unwrap();
    assert_eq!(
        i64::try_from(past.tracks.len()).unwrap(),
        past.total - 1,
        "from the second track"
    );
    let bad = def(json!([{"field": "nope", "op": "is", "value": 1}]));
    assert!(matches!(
        preview(&db, 1, &bad, 0, 0, PREVIEW).await,
        Err(Error::Rules(_))
    ));
}

#[tokio::test]
async fn the_collage_of_a_smart_playlist_follows_its_rules() {
    let (_dir, db) = library().await;
    sqlx::query("UPDATE albums SET cover_source = 'folder', cover_ref = 'c.jpg', cover_hash = 'h'")
        .execute(db.write())
        .await
        .unwrap();
    let id = create(&db, 1, "All", "", &def(json!([]))).await.unwrap();
    let cover = AlbumCover {
        album_id: 1,
        source: "folder".into(),
        reference: "c.jpg".into(),
        hash: "h".into(),
    };
    assert_eq!(collage_albums(&db, id).await.unwrap(), Some(vec![cover]));
    let none = Edit {
        smart: Some(def(json!([{"field": "rating", "op": "eq", "value": 3}]))),
        ..Edit::default()
    };
    update(&db, 1, id, &none).await.unwrap();
    assert_eq!(collage_albums(&db, id).await.unwrap(), Some(vec![]));
}
