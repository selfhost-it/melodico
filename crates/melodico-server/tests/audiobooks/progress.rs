use crate::fixture::{api, get, save, start};
use serde_json::json;

#[tokio::test]
async fn automatic_completion_applies_only_inside_the_final_two_minutes() {
    let (app, router, phone) = start().await;
    sqlx::raw_sql(
        "UPDATE audiobooks SET duration_ms=300000 WHERE id=1;
         UPDATE audiobook_files SET duration_ms=300000 WHERE id=1;
         UPDATE audiobook_chapters SET end_ms=300000 WHERE book_id=1 AND idx=23;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    for (remaining, finished) in [
        (180_000, false),
        (120_000, false),
        (119_999, true),
        (100_000, true),
    ] {
        let saved = save(&router, &phone, 1, 300_000 - remaining).await;
        assert_eq!(saved["finished"], finished);
        assert_eq!(saved["position_ms"], 300_000 - remaining);
    }
    assert_eq!(
        get(&router, &phone, "/api/audiobooks/1").await["book"]["status"],
        "finished"
    );
    api(
        &router,
        &phone,
        "PUT",
        "/api/me/prefs",
        json!({"book_auto_finish":false}),
        200,
    )
    .await;
    assert_eq!(save(&router, &phone, 1, 200_000).await["finished"], false);
    assert_eq!(save(&router, &phone, 1, 300_000).await["finished"], true);
    app.stop().await;
}

#[tokio::test]
async fn devices_share_only_their_own_progress_and_resume_the_last_update() {
    let (app, router, phone) = start().await;
    let desktop = app.cookie(1, None, None).await;
    let (id, _) = app.user("mia", "user").await;
    let other = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/1";
    let list = get(
        &router,
        &phone,
        "/api/audiobooks?status=not_started&narrator=Mia%20Vale&sort=author",
    )
    .await;
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"][0]["title"], "Crossing");
    assert_eq!(
        get(&router, &phone, "/api/audiobooks?q=LIGHT&sort=duration").await["total"],
        1
    );
    let initial = get(&router, &desktop, url).await;
    assert_eq!(initial["book"]["status"], "not_started");
    assert_eq!(initial["folder"], "Northern Tales 2");
    assert_eq!(initial["chapters"][5]["file_offset_ms"], 5000);
    assert_eq!(initial["files"][0]["name"], "The Lighthouse.m4b");
    assert!(!initial.to_string().contains("fingerprint"));
    assert!(!initial.to_string().contains("Northern Tales 2/"));
    let saved = save(&router, &phone, 1, 5500).await;
    assert_eq!(saved["chapter_idx"], 5);
    assert_eq!(get(&router, &desktop, url).await["book"]["progress"], saved);
    assert!(get(&router, &other, url).await["book"]["progress"].is_null());
    let second = save(&router, &desktop, 2, 2000).await;
    assert_eq!(second["chapter_idx"], 1);
    let chapter = &get(&router, &desktop, "/api/audiobooks/2").await["chapters"][1];
    assert_eq!(chapter["file_id"], 3);
    assert_eq!(chapter["file_offset_ms"], 0);
    let recent = "/api/audiobooks?status=in_progress&sort=recent&limit=1";
    assert_eq!(get(&router, &phone, recent).await["items"][0]["id"], 2);
    let (a, b) = tokio::join!(
        save(&router, &phone, 1, 3000),
        save(&router, &desktop, 1, 1000)
    );
    let after = get(&router, &desktop, url).await;
    let value = &after["book"]["progress"];
    assert!(value == &a || value == &b);
    let rewind = save(&router, &desktop, 1, 500).await;
    let page = get(&router, &phone, recent).await;
    assert_eq!(page["items"][0]["progress"], rewind);
    assert_eq!(page["total"], 2);
    sqlx::raw_sql(
        "UPDATE audiobooks SET folder_path='Moved' WHERE id=1;
        UPDATE audiobook_files SET path='Moved/The Lighthouse.m4b' WHERE id=1;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let moved = get(&router, &phone, url).await;
    assert_eq!(moved["folder"], "Moved");
    assert_eq!(moved["book"]["progress"], rewind);
    assert_eq!(save(&router, &phone, 1, 24000).await["finished"], true);
    assert_eq!(
        get(&router, &desktop, "/api/audiobooks?status=finished").await["total"],
        1
    );
    assert_eq!(save(&router, &desktop, 1, 0).await["finished"], false);
    assert_eq!(
        get(&router, &phone, url).await["book"]["status"],
        "in_progress"
    );
    for ms in [-1, 24001] {
        api(
            &router,
            &phone,
            "PUT",
            "/api/audiobooks/1/progress",
            json!({"position_ms":ms}),
            422,
        )
        .await;
    }
    app.stop().await;
}

#[tokio::test]
async fn a_save_counts_from_its_file_when_the_book_has_it() {
    let (app, router, cookie) = start().await;
    // Files 2, 3 and 4 of this book last two seconds each. File 1 is of another book.
    for (file, at, saved) in [
        (3, 500, 2500),
        (4, 2000, 6000),
        (1, 500, 1000),
        (3, 2001, 1000),
        (3, -1, 1000),
    ] {
        let body = json!({"position_ms": 1000, "file": {"id": file, "position_ms": at}});
        let url = "/api/audiobooks/2/progress";
        let answer = api(&router, &cookie, "PUT", url, body, 200).await;
        assert_eq!(answer["position_ms"], saved, "file {file} at {at}");
    }
    app.stop().await;
}

#[tokio::test]
async fn home_matches_three_status_queries_including_ties_and_the_seventh_book() {
    let (app, router, phone) = start().await;
    let desktop = app.cookie(1, None, None).await;
    let (id, _) = app.user("mia", "user").await;
    let other = app.cookie(id, None, None).await;
    let shelf = "/api/audiobooks?sort=home&limit=7";
    // Compare complete cards to the three lists, including their personal state.
    let check = async |cookie: &str| {
        let mut expected = Vec::new();
        for filter in [
            "status=in_progress&sort=recent",
            "status=not_started&sort=added",
            "status=finished&sort=recent",
        ] {
            let path = format!("/api/audiobooks?{filter}&limit=7");
            let page = get(&router, cookie, &path).await;
            expected.extend(page["items"].as_array().unwrap().iter().cloned());
        }
        expected.truncate(7);
        let actual = get(&router, cookie, shelf).await;
        assert_eq!(actual["items"], json!(expected));
    };
    check(&phone).await;
    save(&router, &phone, 1, 1500).await;
    check(&desktop).await;
    save(&router, &desktop, 2, 6000).await;
    check(&phone).await;
    sqlx::raw_sql(
        "UPDATE audiobooks SET added_at=7;
         WITH RECURSIVE n(i) AS (SELECT 3 UNION ALL SELECT i+1 FROM n WHERE i<10)
         INSERT INTO audiobooks(id,folder_path,title,kind,duration_ms,added_at,missing_since)
         SELECT i,'Dir'||i,'Title'||i,'files',2000,i%3,CASE WHEN i=10 THEN 1 END FROM n;
         INSERT INTO audiobook_progress(user_id,book_id,chapter_idx,position_ms,updated_at,finished)
         VALUES (1,7,0,100,10,0),(1,3,0,100,10,0),(1,6,0,2000,11,1),(1,4,0,2000,11,1),
                (1,8,0,2000,12,1),(1,10,0,500,30,0);
         UPDATE audiobook_progress SET updated_at=9 WHERE book_id<3;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    check(&desktop).await;
    check(&other).await;
    assert_eq!(get(&router, &phone, shelf).await["total"], 9);
    save(&router, &desktop, 1, 24000).await;
    check(&phone).await;
    api(
        &router,
        &phone,
        "DELETE",
        "/api/audiobooks/1/progress",
        json!(null),
        204,
    )
    .await;
    check(&desktop).await;
    app.stop().await;
}
